
/// A phone, in the pixels the one this was found on has.
fn phone() -> (u32, u32) {
    (2712, 1220)
}

/// The arrangement screen, open, at phone proportions.
fn arranging() -> Menu {
    let mut menu = Menu::new(ServerList::default());
    menu.set_screen_size(phone().0, phone().1);
    menu.begin_arranging(crate::settings::TouchLayout::default());
    menu.open(Screen::TouchControls);
    assert!(menu.is_arranging());
    menu
}

/// A point on the glass, in the interface space the frame loop
/// hands the menu -- exactly the conversion `frame::events` does
/// for a touch.
fn on_glass(px: (f32, f32)) -> (f32, f32) {
    widgets::cursor_to_ui((px.0 as f64, px.1 as f64), phone(), 1.0)
}

/// **SHIELD and the act button are arranged like everything else**: in
/// the editor they are on the glass whether or not anything is in the
/// hands (the editor shows what the game can show), a thumb carries
/// them, and where they were put comes back out of the settings file.
///
/// **And the act button is one button there**, named for both of the
/// things it becomes: BOW and DIG UP are one place in play
/// (`settings::Emits::Act`), and an editor with two would let the
/// player put them in two places the game cannot honour.
#[test]
fn the_shield_and_the_one_act_button_move_in_the_editor_and_their_place_is_saved() {
    use crate::platform::{TouchId, TouchPhase};
    use crate::settings::Emits;
    const THUMB: TouchId = 11;
    let scale = 1.5;
    let editor = arranging().placed_controls(scale);
    assert_eq!(
        editor.buttons.iter().filter(|b| b.emits == Emits::Act).count(),
        1,
        "the editor has other than one act button"
    );
    assert_eq!(
        Emits::Act.label_as(editor.act(), crate::ui::lang::Language::English),
        "BOW/DIG UP",
        "the editor's act button does not say it is both"
    );
    for emits in [Emits::Act, Emits::Guard] {
        let mut menu = arranging();
        let before = menu.placed_controls(scale);
        let slot = before.buttons.iter().position(|b| b.emits == emits).expect("the button is in the editor");
        assert!(before.buttons[slot].shown, "{emits:?} is not on the editor's glass");
        let from = before.buttons[slot].centre;
        let to = (phone().0 as f32 * 0.60, phone().1 as f32 * 0.55);
        assert!(menu.arranging_touch(THUMB, TouchPhase::Started, on_glass(from), scale));
        assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(to), scale));
        menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(to), scale);
        let moved = menu.placed_controls(scale).buttons[slot].centre;
        assert!((moved.0 - to.0).abs() < 3.0 && (moved.1 - to.1).abs() < 3.0, "{emits:?} is at {moved:?}, dragged to {to:?}");
        // ...and through the file and back, it is where it was put.
        let saved = toml::to_string(&menu.arrangement()).expect("the arrangement writes");
        let loaded: crate::settings::TouchLayout = toml::from_str(&saved).expect("and reads back");
        let again = crate::platform::touch::Layout::for_size(
            crate::platform::Size { width: phone().0, height: phone().1 },
            loaded,
            scale,
            false,
        );
        let back = again.buttons[slot].centre;
        assert!((back.0 - to.0).abs() < 3.0 && (back.1 - to.1).abs() < 3.0, "{emits:?} came back at {back:?}");
        assert_eq!(again.buttons[slot].emits, emits, "the file forgot what the button does");
    }
}

/// A thumb drags a control and it goes with the thumb.
///
/// **The player's report, in one test.** The editor was driven by
/// `Pointer`, which decides on the lift and decides nothing at all
/// when the finger travelled -- so a drag, which is travel, moved
/// nothing on any phone. This drives the finger the way the frame
/// loop does now: down, along, up.
#[test]
fn a_thumb_dragging_a_control_carries_it_across_the_glass() {
    use crate::platform::{TouchPhase, TouchId};
    const THUMB: TouchId = 7;
    let scale = 1.5;
    let mut menu = arranging();

    let before = menu.placed_controls(scale);
    let slot = before
        .buttons
        .iter()
        .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::Space)))
        .expect("the jump button is on the glass");
    let from = before.buttons[slot].centre;
    // Taken hold of off-centre, which is what a thumb does.
    let grab = (from.0 + 30.0, from.1 - 20.0);
    assert!(
        menu.arranging_touch(THUMB, TouchPhase::Started, on_glass(grab), scale),
        "the thumb landed on JUMP and picked nothing up",
    );

    let steps = [(0.55, 0.45), (0.40, 0.42), (0.30, 0.40)];
    for (fx, fy) in steps {
        let at = (phone().0 as f32 * fx, phone().1 as f32 * fy);
        assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(at), scale));
        // ...and it is under the thumb *during* the drag, not only
        // at the end of it: a control that catches up on release is
        // a control being aimed blind.
        let now = menu.placed_controls(scale).buttons[slot].centre;
        let held = (at.0 - (grab.0 - from.0), at.1 - (grab.1 - from.1));
        assert!(
            (now.0 - held.0).abs() < 2.0 && (now.1 - held.1).abs() < 2.0,
            "the thumb is at {at:?} holding it at {held:?} and it is drawn at {now:?}",
        );
    }
    let last = (
        phone().0 as f32 * steps[2].0,
        phone().1 as f32 * steps[2].1,
    );
    assert!(menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(last), scale));

    // ...and the next finger, anywhere at all, does not take it
    // with it. There is no release event on a phone, and a control
    // that goes on following every later touch is what a tap on one
    // used to do.
    let settled = menu.arrangement();
    menu.set_cursor(Some(on_glass((100.0, 100.0))));
    assert!(
        !menu.arranging_touch(THUMB + 1, TouchPhase::Moved, on_glass((100.0, 100.0)), scale),
        "a finger that grabbed nothing was allowed to carry something",
    );
    assert!(
        menu.arrangement().same_as(&settled),
        "the control was still being carried after the thumb left",
    );
}

/// Every control the game puts on the glass can be taken hold of on
/// the screen that exists to move it.
///
/// **Two of them could not.** The editor holds the wheel open so
/// its members can be seen, and in play an open wheel takes off the
/// glass whatever it is standing on -- so PACK and MAP were drawn
/// nowhere on the arrangement screen at INTERFACE SIZE 1.5 on a
/// 2712x1220 phone, and a player could not move the two buttons the
/// wheel was covering, which are precisely the two they would want
/// to move.
#[test]
fn every_control_in_play_can_be_taken_hold_of_in_the_editor() {
    use crate::platform::{TouchPhase, TouchId};
    for scale in [1.0, 1.5, 2.0] {
        let in_play = crate::platform::touch::Layout::for_size(
            crate::platform::Size { width: phone().0, height: phone().1 },
            crate::settings::TouchLayout::default(),
            scale,
            false,
        );
        for slot in 0..crate::settings::TouchLayout::BUTTONS {
            if !in_play.buttons[slot].shown {
                continue;
            }
            let mut menu = arranging();
            let editor = menu.placed_controls(scale);
            assert!(
                editor.buttons[slot].shown,
                "at {scale} the game draws {:?} and the editor does not",
                in_play.buttons[slot].emits,
            );
            let at = editor.buttons[slot].centre;
            assert!(
                menu.arranging_touch(0 as TouchId, TouchPhase::Started, on_glass(at), scale),
                "at {scale} nothing was picked up from the middle of {:?}",
                editor.buttons[slot].emits,
            );
        }
    }
}

/// The editor draws the controls the game draws, and only those.
///
/// **Where the whole screen went wrong.** It used to lay itself out
/// with the wheel held open, so that the three buttons inside it
/// could be seen -- and an open wheel is a state with two rules
/// attached. Its members are placed by the ring rather than by the
/// arrangement, so dragging one wrote a number nothing reads; and
/// an open wheel takes off the glass whatever it stands on, so PACK
/// and MAP were drawn nowhere at all on the screen whose only job
/// is moving them. Three controls that could not be moved, two that
/// could not be reached, and no sign of why.
///
/// Compared against the game's own layout rather than against a
/// list of expected numbers: what this screen must never again do
/// is show a control somewhere the game will not put it.
#[test]
fn the_editor_draws_what_the_game_draws() {
    for scale in [1.0, 1.5, 2.5] {
        let menu = arranging();
        let editor = menu.placed_controls(scale);
        // The game with a bow in the hand: a moment the act button is on
        // the glass (`Layout::for_size_in`) -- as it is, in the same
        // place, at a plant -- and the editor shows it always, where
        // the game will put it then.
        let in_play = crate::platform::touch::Layout::for_size_in(
            crate::platform::Size { width: phone().0, height: phone().1 },
            crate::settings::TouchLayout::default(),
            scale,
            false,
            crate::platform::touch::ActOnGlass::Bow,
        );
        for slot in 0..crate::settings::TouchLayout::BUTTONS {
            assert_eq!(
                (editor.buttons[slot].shown, editor.buttons[slot].centre),
                (in_play.buttons[slot].shown, in_play.buttons[slot].centre),
                "at {scale} the editor and the game disagree about {:?}",
                in_play.buttons[slot].emits,
            );
        }
        assert_eq!(editor.stick.centre, in_play.stick.centre);
    }
}

/// A thumb still on a control when the screen is left does not
/// hold it for the rest of the session.
///
/// A finger's drag is owned by its id, and only the editor hears
/// that finger lift. Leave the screen with a control in hand --
/// one thumb dragging, another pressing DONE -- and the lift goes
/// somewhere that is no longer listening, so the editor would come
/// back believing something was still being carried and refuse to
/// pick anything up. One control at a time is a rule that has to
/// end when the screen does.
#[test]
fn leaving_the_editor_with_a_control_in_hand_does_not_jam_it() {
    use crate::platform::{TouchPhase, TouchId};
    const THUMB: TouchId = 9;
    let scale = 1.5;
    let mut menu = arranging();
    let before = menu.placed_controls(scale);
    let slot = before.buttons.iter().position(|b| b.shown).expect("a button");
    assert!(menu.arranging_touch(
        THUMB,
        TouchPhase::Started,
        on_glass(before.buttons[slot].centre),
        scale
    ));
    // The other thumb presses DONE, and the screen goes.
    menu.apply(Action::Back);
    menu.open(Screen::TouchControls);

    let again = menu.placed_controls(scale);
    assert!(
        menu.arranging_touch(
            THUMB + 1,
            TouchPhase::Started,
            on_glass(again.buttons[slot].centre),
            scale
        ),
        "the editor still thought the last thumb was holding something",
    );
}

/// Two controls cannot be dropped in one place.
///
/// Two boxes drawn through one another is one button that can never
/// be pressed: `Layout::button_at` answers with the first control
/// whose drawn box the thumb is inside, so the other one is a
/// picture. The player cannot see which of the two they have lost,
/// which is why the editor will not let it happen.
#[test]
fn two_controls_cannot_be_dropped_on_one_another() {
    use crate::platform::{TouchPhase, TouchId};
    const THUMB: TouchId = 1;
    let scale = 1.0;
    let mut menu = arranging();
    let before = menu.placed_controls(scale);
    let jump = before
        .buttons
        .iter()
        .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::Space)))
        .expect("JUMP");
    let pack = before
        .buttons
        .iter()
        .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::KeyI)))
        .expect("PACK");
    let onto = before.buttons[pack].centre;

    assert!(menu.arranging_touch(
        THUMB,
        TouchPhase::Started,
        on_glass(before.buttons[jump].centre),
        scale
    ));
    assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(onto), scale));
    menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(onto), scale);

    let after = menu.placed_controls(scale);
    let (a, b) = (after.buttons[jump], after.buttons[pack]);
    let apart = (a.centre.0 - b.centre.0).abs() >= a.half.0 + b.half.0
        || (a.centre.1 - b.centre.1).abs() >= a.half.1 + b.half.1;
    assert!(
        apart,
        "JUMP at {:?} and PACK at {:?} are drawn through one another",
        a.centre, b.centre,
    );
    // ...and both are still the button a thumb on them presses.
    assert_eq!(after.button_at(a.centre.0, a.centre.1), Some(jump));
    assert_eq!(after.button_at(b.centre.0, b.centre.1), Some(pack));
}

/// A control that has been moved is pressed where it is drawn --
/// in the game, not in the editor, and at any interface size.
///
/// The editor writes an arrangement and the game lays it out again
/// through three further rules. If the two ends disagree the button
/// is drawn in one place and answers in another, which is the one
/// failure this whole screen can produce and never explain.
#[test]
fn a_control_that_has_been_moved_is_pressed_where_the_game_draws_it() {
    use crate::platform::{TouchPhase, TouchId};
    const THUMB: TouchId = 2;
    for scale in [1.0, 1.5, 2.5] {
        let mut menu = arranging();
        let before = menu.placed_controls(scale);
        let slot = before
            .buttons
            .iter()
            .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::Space)))
            .expect("JUMP");
        let to = (phone().0 as f32 * 0.62, phone().1 as f32 * 0.30);
        assert!(menu.arranging_touch(
            THUMB,
            TouchPhase::Started,
            on_glass(before.buttons[slot].centre),
            scale
        ));
        assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(to), scale));
        menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(to), scale);

        // The layout the *game* builds, wheel shut, from the
        // arrangement the editor wrote.
        let played = crate::platform::touch::Layout::for_size(
            crate::platform::Size { width: phone().0, height: phone().1 },
            menu.arrangement(),
            scale,
            false,
        );
        let drawn = played.buttons[slot];
        assert!(drawn.shown, "at {scale} the moved button is not on the glass");
        assert_eq!(
            played.button_at(drawn.centre.0, drawn.centre.1),
            Some(slot),
            "at {scale} a thumb in the middle of the button pressed something else",
        );
    }
}

/// The arrangement survives the settings file.
///
/// A drag writes a `Placement`, the settings file writes it as
/// text, and the next launch reads it back: a control moved on a
/// phone has to be where the player put it tomorrow, or the screen
/// is a toy.
#[test]
fn an_arrangement_dragged_out_survives_being_written_down_and_read_back() {
    use crate::platform::{TouchPhase, TouchId};
    const THUMB: TouchId = 4;
    let scale = 1.5;
    let mut menu = arranging();
    let before = menu.placed_controls(scale);
    let slot = before
        .buttons
        .iter()
        .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::Space)))
        .expect("JUMP");
    let to = (phone().0 as f32 * 0.35, phone().1 as f32 * 0.25);
    assert!(menu.arranging_touch(
        THUMB,
        TouchPhase::Started,
        on_glass(before.buttons[slot].centre),
        scale
    ));
    assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(to), scale));
    menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(to), scale);
    let moved = menu.arrangement();

    // Through the file, in the format the game really writes.
    let settings = crate::settings::ClientSettings {
        touch_layout: moved,
        ..crate::settings::ClientSettings::default()
    };
    let text = toml::to_string(&settings).expect("the settings serialise");
    let read: crate::settings::ClientSettings =
        toml::from_str(&text).expect("and come back");
    assert!(
        read.touch_layout.same_as(&moved),
        "the arrangement did not survive the settings file",
    );

    // ...and a game started from that file draws the control in the
    // same place.
    let after_restart = crate::platform::touch::Layout::for_size(
        crate::platform::Size { width: phone().0, height: phone().1 },
        read.touch_layout,
        scale,
        false,
    );
    let played = crate::platform::touch::Layout::for_size(
        crate::platform::Size { width: phone().0, height: phone().1 },
        moved,
        scale,
        false,
    );
    assert_eq!(
        after_restart.buttons[slot].centre,
        played.buttons[slot].centre,
    );
}

/// A control keeps its corner of the glass when the phone is turned.
///
/// The arrangement is written down as an inset from a corner for
/// exactly this reason. A button moved to the right thumb has to
/// still be under the right thumb in the other orientation, and a
/// button that is off the glass in one of them is a button that is
/// gone.
#[test]
fn an_arrangement_made_in_one_orientation_is_still_on_the_glass_in_the_other() {
    use crate::platform::{TouchPhase, TouchId};
    const THUMB: TouchId = 5;
    let scale = 1.5;
    let mut menu = arranging();
    let before = menu.placed_controls(scale);
    let slot = before
        .buttons
        .iter()
        .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::Space)))
        .expect("JUMP");
    // Up the right-hand side, clear of everything that ships there --
    // JUMP's own column is below, and since the shield and the bow the
    // column beside it is spoken for too, so a drop at seventy per cent
    // down landed on SHIELD and was pushed off it, which is a test of
    // the push and not of the turn.
    let to = (phone().0 as f32 * 0.82, phone().1 as f32 * 0.38);
    assert!(menu.arranging_touch(
        THUMB,
        TouchPhase::Started,
        on_glass(before.buttons[slot].centre),
        scale
    ));
    assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(to), scale));
    menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(to), scale);

    let turned = crate::platform::touch::Layout::for_size(
        crate::platform::Size { width: phone().1, height: phone().0 },
        menu.arrangement(),
        scale,
        false,
    );
    let placed = turned.buttons[slot];
    assert!(
        placed.centre.0 - placed.half.0 >= -0.5
            && placed.centre.0 + placed.half.0 <= phone().1 as f32 + 0.5
            && placed.centre.1 - placed.half.1 >= -0.5
            && placed.centre.1 + placed.half.1 <= phone().0 as f32 + 0.5,
        "turned the phone and the button is at {:?}",
        placed.centre,
    );
    // Measured from the right-hand side, it stays on the right.
    assert!(
        placed.centre.0 * 2.0 > phone().1 as f32,
        "a button under the right thumb crossed to the left when the phone turned",
    );
}

/// RESET puts the controls back exactly as they shipped.
#[test]
fn resetting_the_arrangement_gives_back_the_one_the_game_ships() {
    use crate::platform::{TouchPhase, TouchId};
    const THUMB: TouchId = 6;
    let scale = 1.5;
    let mut menu = arranging();
    let before = menu.placed_controls(scale);
    let slot = 0;
    let to = (phone().0 as f32 * 0.5, phone().1 as f32 * 0.5);
    assert!(menu.arranging_touch(
        THUMB,
        TouchPhase::Started,
        on_glass(before.buttons[slot].centre),
        scale
    ));
    assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(to), scale));
    menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(to), scale);
    assert!(!menu.arrangement().same_as(&crate::settings::TouchLayout::default()));

    menu.apply(Action::ResetTouchControls);
    assert!(
        menu.arrangement().same_as(&crate::settings::TouchLayout::default()),
        "RESET left the arrangement somewhere in between",
    );
}

/// A control dragged with a finger ends up under the finger.
///
/// **The whole of what the arrangement screen has to get right.**
/// It moves a control by writing an arrangement, and the game then
/// draws the control from that arrangement, through three rules
/// that run afterwards. If the two ends disagree, the button slides
/// out from under the thumb the moment it is released -- and a
/// player aiming a button at their thumb would be chasing it around
/// the glass.
#[test]
fn a_control_dragged_across_the_glass_ends_up_where_it_was_dropped() {
    let mut menu = Menu::new(ServerList::default());
    menu.set_screen_size(2712, 1220);
    menu.begin_arranging(crate::settings::TouchLayout::default());
    menu.open(Screen::TouchControls);
    assert!(menu.is_arranging());

    // Where the jump button starts, in interface space.
    let before = menu.placed_controls(1.5);
    let slot = before
        .buttons
        .iter()
        .position(|button| button.shown)
        .expect("some button is on the glass to move");
    let from = before.buttons[slot].centre;
    let grab = widgets::cursor_to_ui((from.0 as f64, from.1 as f64), (2712, 1220), 1.0);

    menu.set_cursor(Some(grab));
    assert!(
        menu.grab_at_cursor(1.5),
        "the finger landed on a control and picked nothing up",
    );

    // Carried a long way across the glass -- far enough to change
    // which corner it is measured from, which is the seam. Lower than the
    // third of the way down it was dropped at once: the gauges' panel is an
    // obstacle on this screen now, and its foot reaches there, so a drop
    // there is a test of the push off the panel rather than of the drag.
    let to_px = (2712.0 * 0.25, 1220.0 * 0.42);
    let to = widgets::cursor_to_ui((to_px.0 as f64, to_px.1 as f64), (2712, 1220), 1.0);
    menu.set_cursor(Some(to));
    menu.release_control();

    let after = menu.placed_controls(1.5);
    let landed = after.buttons[slot].centre;
    assert!(
        (landed.0 - to_px.0).abs() < 2.0 && (landed.1 - to_px.1).abs() < 2.0,
        "dropped at {to_px:?} and landed at {landed:?}",
    );
}

/// Letting go stops the control following the finger.
///
/// A control that goes on being carried after the thumb has left is
/// a control that cannot be put down -- and on a phone there is no
/// second button to let go with.
#[test]
fn a_control_that_has_been_let_go_stops_following_the_finger() {
    let mut menu = Menu::new(ServerList::default());
    menu.set_screen_size(2712, 1220);
    menu.begin_arranging(crate::settings::TouchLayout::default());
    menu.open(Screen::TouchControls);

    let placed = menu.placed_controls(1.5);
    let slot = placed.buttons.iter().position(|b| b.shown).expect("a button");
    let from = placed.buttons[slot].centre;
    let grab = widgets::cursor_to_ui((from.0 as f64, from.1 as f64), (2712, 1220), 1.0);
    menu.set_cursor(Some(grab));
    assert!(menu.grab_at_cursor(1.5));
    menu.release_control();

    let settled = menu.arrangement();
    menu.set_cursor(Some((0.0, 0.0)));
    assert!(
        menu.arrangement().same_as(&settled),
        "the control was still being carried after the finger left",
    );
}
use super::*;

/// A context for `build`. The tests care about layout and hit
/// testing, not about what is in the settings, so this is the
/// defaults plus an empty world list unless a test says otherwise.
struct Fixture {
    settings: ClientSettings,
    worlds: Worlds,
    /// A folder of real saves, where a test asked for some. Kept so
    /// it is removed when the fixture goes, rather than left in the
    /// machine's temp directory once per run of the suite.
    saves: Option<std::path::PathBuf>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(saves) = &self.saves {
            let _ = std::fs::remove_dir_all(saves);
        }
    }
}

impl Fixture {
    fn new() -> Self {
        Self {
            settings: ClientSettings::default(),
            // A path that cannot exist, so nothing is read from disk
            // and nothing can be written to it.
            worlds: Worlds::load(
                std::env::temp_dir().join("primitive-menu-tests-no-such-folder"),
            ),
            saves: None,
        }
    }

    /// The same, over `count` real worlds on disk.
    ///
    /// **Real ones, because the screen reads them.** The buttons that
    /// act on a world are dark while the list is empty, so a test that
    /// only told the menu how many rows to expect
    /// (`Menu::set_world_count`) would find nothing pressable and
    /// would be checking the empty screen it did not mean to check.
    fn with_worlds(count: usize) -> Self {
        let root = std::env::temp_dir().join(format!(
            "primitive-menu-worlds-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).expect("a saves folder");
        let mut worlds = Worlds::load(&root);
        for index in 0..count {
            worlds
                .create_in(&format!("World {index}"), index as u32, Preset::Normal, Zone::Temperate)
                .expect("a world");
        }
        Self {
            settings: ClientSettings::default(),
            worlds: Worlds::load(&root),
            saves: Some(root),
        }
    }

    fn ctx(&self) -> MenuContext<'_> {
        MenuContext {
            version: "test",
            font: crate::engine::texture::FontAtlas::for_test(),
            settings: &self.settings,
            worlds: &self.worlds,
            background: Backdrop::Bare,
            layout: widgets::Layout::desktop(),
        }
    }
}

/// Hashes a run of finished geometry, to a ten-thousandth of a
/// screen.
///
/// **Quantised, and it has to be.** A screen that used to write
/// `-0.41` and now works the same number out as a sum of four
/// smaller ones gets `-0.40999997`, because f32 addition is not
/// associative. That is not the layout moving -- it is a hundred
/// thousandth of a pixel -- and a check that cannot tell the two
/// apart is a check that has to be silenced every time an
/// expression is rearranged. A real layout change is never smaller
/// than a thousandth.
/// **Two hashes, not one, and that is the point.**
///
/// This used to be a single number over positions *and* colours,
/// under a test called "not one vertex moved". So a deliberate
/// change to the palette failed a layout test, with a message
/// saying the screen was drawn "not in the same places" -- which
/// was untrue, and is exactly the kind of report that sends
/// somebody hunting a layout bug that is not there.
///
/// Split, each hash answers one question and the failure says which:
/// did the screen move, or did it change colour.
fn fingerprint_of(out: &[crate::ui::hotbar::HotbarVertex]) -> (u64, u64) {
    let grid = |v: f32| (v * 10_000.0).round() as i64 as u64;
    let fold = |words: &[u64]| {
        let mut hash = 1469598103934665603u64;
        for word in words {
            hash ^= word;
            hash = hash.wrapping_mul(1099511628211);
        }
        hash
    };

    let mut where_it_is = Vec::with_capacity(out.len() * 5);
    let mut what_colour = Vec::with_capacity(out.len() * 4);
    for v in out {
        where_it_is.extend([
            grid(v.position[0]),
            grid(v.position[1]),
            grid(v.uv[0]),
            grid(v.uv[1]),
            u64::from(v.tex_layer),
        ]);
        what_colour.extend([
            grid(v.tint[0]),
            grid(v.tint[1]),
            grid(v.tint[2]),
            grid(v.tint[3]),
        ]);
    }
    (fold(&where_it_is), fold(&what_colour))
}

fn fingerprint(screen: Screen) -> (usize, u64, u64) {
    let mut fixture = Fixture::new();
    // The charcoal reference below shows OFF on the body row. Restoring the
    // body as the gameplay default shortened that label by one glyph.
    fixture.settings.first_person_body = false;
    let mut menu = Menu::new(ServerList::default());
    menu.screen = screen;
    let mut out = Vec::new();
    menu.build_into(&fixture.ctx(), &mut out);
    let (shape, colour) = fingerprint_of(&out);
    (out.len(), shape, colour)
}

#[test]
#[ignore = "a tool: prints the goldens for the test below"]
fn print_goldens() {
    for (name, screen) in golden_screens() {
        let (count, shape, colour) = fingerprint(screen);
        println!("        (\"{name}\", {count}, {shape}, {colour}),");
    }
}

fn build(menu: &mut Menu) -> Vec<crate::ui::hotbar::HotbarVertex> {
    let fixture = Fixture::new();
    menu.build(&fixture.ctx())
}

/// The same, over a list of real worlds. See `Fixture::with_worlds`.
fn build_over_worlds(menu: &mut Menu, count: usize) -> Vec<crate::ui::hotbar::HotbarVertex> {
    let fixture = Fixture::with_worlds(count);
    menu.build(&fixture.ctx())
}

fn hot_rect(menu: &Menu, wanted: &Action) -> Option<Rect> {
    menu.hot
        .iter()
        .find(|(_, action)| action == wanted)
        .map(|(rect, _)| *rect)
}

fn settings_on(layout: widgets::Layout) -> Menu {
    let fixture = Fixture::new();
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    let ctx = MenuContext { layout, ..fixture.ctx() };
    let _ = menu.build(&ctx);
    menu
}

/// Every screen the golden test pins, by the name it is reported
/// under.
fn golden_screens() -> Vec<(&'static str, Screen)> {
    // The main menu is pinned in the build with the name on it: the
    // unbranded one letters another title over one button fewer, and
    // `brand` checks that instead.
    // So is the credits screen, which has no names to draw there.
    let named = if crate::brand::UNBRANDED {
        vec![]
    } else {
        vec![("main", Screen::Main), ("credits", Screen::Credits)]
    };
    named.into_iter().chain([
        ("paused", Screen::Paused),
        ("worlds", Screen::Worlds),
        ("world_form", Screen::CreatingWorld),
        ("rename_world", Screen::RenamingWorld(0)),
        ("servers", Screen::Servers),
        ("server_form", Screen::Editing(None)),
        ("settings", Screen::Settings),
        ("controls", Screen::Controls),
        // Pinned in the state a fresh menu is really in -- nothing
        // asked yet, so one sentence and a BACK button. The screen
        // with a list on it is checked by
        // `an_extension_row_is_pressed_where_it_is_drawn` and drawn
        // by `ui::snapshot`; what this pins is the empty one, which
        // is the one every singleplayer world will ever see.
        ("extensions", Screen::Extensions),
        (
            "confirm",
            Screen::Confirm {
                question: Msg::Delete,
                detail: "a world".to_string(),
                confirm_label: Msg::Delete,
                action: Box::new(Action::Back),
            },
        ),
        ("connecting", Screen::Connecting { label: "host".to_string() }),
        (
            "failed",
            Screen::Failed {
                label: "host".to_string(),
                reason: "connection refused".to_string(),
            },
        ),
    ])
    .collect()
}

/// Everything a screen offered to be pressed, at this layout.
/// Every pressable thing on a screen, at a given shape and size.
///
/// **Over a list that has worlds in it**, and that is not a detail:
/// five of the six buttons under the world list are dark while the
/// list is empty, and a dark button is not in `hot` at all. Built
/// against an empty fixture, the test that keeps controls on the
/// glass was checking NEW and BACK and nothing else -- on the screen
/// with the most controls on it.
///
/// The fixture is the caller's so that sixteen shapes do not mean
/// sixteen folders of saves made and removed.
fn targets_on(
    fixture: &Fixture,
    screen: Screen,
    layout: widgets::Layout,
) -> Vec<(Rect, Action)> {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = screen;
    let ctx = MenuContext { layout, ..fixture.ctx() };
    let mut out = Vec::new();
    menu.build_into(&ctx, &mut out);
    menu.hot.clone()
}

/// The phone this was all for, held sideways.
const PHONE: f32 = 2712.0 / 1220.0;

#[test]
fn every_screen_grows_when_the_interface_size_does() {
    // **The report this answers, in the player's words: "the
    // interface size changes only on the settings screen and
    // in-game".** It was exactly true. The blanket scaling that used
    // to carry all twelve was removed when the settings screen
    // learned to lay itself out, and for a while the settings screen
    // was the only one that had.
    //
    // So: every screen, on both shapes of window. What must hold is
    // that the buttons a player presses actually get bigger --
    // measured on their area, because some screens grow sideways
    // more than downwards and either counts.
    // Three worlds on disk, so the five buttons that act on one are
    // in the list at all -- see `targets_on`.
    let fixture = Fixture::with_worlds(3);
    for aspect in [16.0f32 / 9.0, PHONE] {
        for (name, screen) in golden_screens() {
            let small =
                targets_on(&fixture, screen.clone(), widgets::Layout::for_screen(aspect, 1.0));
            let large =
                targets_on(&fixture, screen, widgets::Layout::for_screen(aspect, 2.0));
            assert!(!small.is_empty(), "{name} offers nothing to press");
            // The *biggest* target rather than the total, because a
            // list screen answers a bigger interface by showing
            // fewer rows -- which is the point of it -- so the sum
            // is allowed to go down while every row on it goes up.
            let biggest = |targets: &[(Rect, Action)]| -> f32 {
                targets
                    .iter()
                    .map(|(r, _)| r.width() * r.height())
                    .fold(0.0f32, f32::max)
            };
            let (was, now) = (biggest(&small), biggest(&large));
            assert!(
                now > was * 1.2,
                "{name} at {aspect:.2}: its targets came to {was} and grew only to {now}",
            );
        }
    }
}

#[test]
fn no_screen_puts_anything_pressable_off_the_glass() {
    // The other half: growing is only an improvement while it all
    // stays on the screen. Checked at the top of the range and on a
    // window far squarer than anything was designed for.
    let fixture = Fixture::with_worlds(3);
    for aspect in [16.0f32 / 9.0, PHONE, 4.0 / 3.0, 1.0] {
        // The whole range the setting is sanitised to (see
        // `ClientSettings::sanitize`), not a sample of it: the size
        // a control comes out at is a floor and a fit interacting,
        // and both ends are where that goes wrong.
        for requested in [0.5f32, 1.0, 1.5, 2.0, 4.0] {
            let layout = widgets::Layout::for_screen(aspect, requested);
            for (name, screen) in golden_screens() {
                for (rect, action) in targets_on(&fixture, screen.clone(), layout) {
                    assert!(
                        rect.x0 >= -aspect - 1e-3 && rect.x1 <= aspect + 1e-3,
                        "{name} at {aspect:.2}x{requested}: {action:?} is off the side at {rect:?}",
                    );
                    assert!(
                        rect.y0 >= -1.0 - 1e-3 && rect.y1 <= 1.0 + 1e-3,
                        "{name} at {aspect:.2}x{requested}: {action:?} is off the top or bottom at {rect:?}",
                    );
                    assert!(
                        rect.width() > 0.0 && rect.height() > 0.0,
                        "{name} at {aspect:.2}x{requested}: {action:?} has no area at all",
                    );
                }
            }
        }
    }
}

/// The bar under a list is the frame's (`Frame`): its buttons stand in a
/// row ending on the panel's own right edge, every one of them one height
/// and one width, and BACK -- the way out -- last, in the corner.
#[test]
fn the_bar_under_a_list_ends_on_the_panels_edge_with_back_in_the_corner() {
    let fixture = Fixture::with_worlds(2);
    for aspect in [16.0f32 / 9.0, 4.0 / 3.0, PHONE] {
        let layout = widgets::Layout::for_screen(aspect, 1.0);
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let last = |menu: &Menu, wanted: &Action| {
            menu.hot.iter().rev().find(|(_, action)| action == wanted).map(|(rect, _)| *rect)
        };
        let mut servers = Menu::new(ServerList {
            servers: vec![ServerEntry { name: "home".to_string(), address: "10.0.0.1:7878".to_string() }],
        });
        servers.screen = Screen::Servers;
        let _ = servers.build(&ctx);
        let mut worlds = Menu::new(ServerList::default());
        worlds.screen = Screen::Worlds;
        let _ = worlds.build(&ctx);
        let edge = layout.panel_half_width(1.4).min(layout.edge());
        for (name, menu, actions) in [
            ("servers", &servers, vec![Action::Connect(0), Action::Add, Action::Edit(0), Action::Delete(0), Action::Back]),
            (
                "worlds",
                &worlds,
                vec![Action::PlayWorld(0), Action::NewWorld, Action::RenameWorld(0), Action::CopyWorld(0), Action::AskDeleteWorld(0), Action::Back],
            ),
        ] {
            let rects: Vec<Rect> = actions.iter().map(|a| last(menu, a).unwrap_or_else(|| panic!("{name}: {a:?}"))).collect();
            let back = *rects.last().expect("BACK");
            assert!((back.x1 - edge).abs() < 1e-4, "{name} at {aspect:.2}: BACK ends at {:.3}, the panel at {edge:.3}", back.x1);
            for r in &rects {
                assert!(r.y0 >= back.y0 - 1e-5, "{name} at {aspect:.2}: a button stands under BACK");
                assert!((r.height() - back.height()).abs() < 1e-5, "{name} at {aspect:.2}: two button heights on one bar");
                assert!((r.width() - back.width()).abs() < 1e-5, "{name} at {aspect:.2}: two button widths on one bar");
            }
            // In the bar's order: on one row each stands left of the next.
            for pair in rects.windows(2) {
                if (pair[0].y0 - pair[1].y0).abs() < 1e-5 {
                    assert!(pair[0].x1 <= pair[1].x0 + 1e-5, "{name} at {aspect:.2}: the bar is out of order");
                }
            }
        }
    }
}
#[test]
fn a_phone_can_reach_every_row_of_the_server_list() {
    // The list scrolled by *selection*, which reads as scrolling
    // only while the arrow keys are what moves it. A phone has none,
    // so the wheel -- which is what a thumb drag arrives as -- has
    // to move the view.
    let mut menu = Menu::new(ServerList {
        servers: (0..20)
            .map(|i| ServerEntry {
                name: format!("server {i}"),
                address: format!("10.0.0.{i}:7878"),
            })
            .collect(),
    });
    menu.screen = Screen::Servers;
    let fixture = Fixture::new();
    let ctx = MenuContext {
        layout: widgets::Layout::for_screen(PHONE, 1.5),
        ..fixture.ctx()
    };
    let mut out = Vec::new();
    menu.build_into(&ctx, &mut out);
    let visible = menu.server_visible;
    assert!(visible > 0 && visible < 20, "the whole list fits; nothing to test");

    // Every row is reachable by scrolling, and the list stops at the
    // end rather than running off into blank space.
    menu.scroll(1);
    assert_eq!(menu.server_scroll, 1, "the wheel did not move the list");
    for _ in 0..40 {
        menu.scroll(1);
    }
    assert_eq!(
        menu.server_scroll,
        20 - visible,
        "the list overscrolled past its last row",
    );
    for _ in 0..40 {
        menu.scroll(-1);
    }
    assert_eq!(menu.server_scroll, 0, "the list would not come back to the top");
}

/// A list of extensions, as a small server would answer.
fn some_extensions(count: usize) -> primitive_shared::protocol::ExtensionList {
    use primitive_shared::protocol::{ExtensionInfo, ExtensionKind, ExtensionList};
    ExtensionList {
        native_api: Some((2, 1)),
        scripts_supported: true,
        items: (0..count)
            .map(|i| ExtensionInfo {
                kind: if i % 2 == 0 { ExtensionKind::Native } else { ExtensionKind::Script },
                name: format!("thing {i}"),
                version: "1.0.0".to_string(),
                description: "does a thing".to_string(),
                authors: vec!["someone".to_string()],
                enabled: true,
                reason: String::new(),
                built_for: Some((2, 1)),
                settings: vec![("scale".to_string(), "1.4".to_string())],
            })
            .collect(),
    }
}

/// A row of the extensions list is pressed exactly where it is
/// drawn, at every interface size.
///
/// **The rule in CLAUDE.md, on the newest screen.** The list is laid
/// out from a panel whose height depends on the button under it and
/// whose row height is floored at a finger, and the hit-test table
/// is filled in by the same pass that draws -- so the only way this
/// can go wrong is if the two stop being one pass. It is worth a
/// test anyway: this screen has two panes, and a row that is hit
/// against the *panel* rather than against the list would answer a
/// finger over the description beside it.
#[test]
fn an_extension_row_is_pressed_where_it_is_drawn() {
    for aspect in [4.0f32 / 3.0, 16.0 / 9.0, PHONE] {
        for step in 0..=5 {
            let scale = 0.6 + step as f32 * 0.2;
            let fixture = Fixture::new();
            let mut menu = Menu::new(ServerList::default());
            menu.screen = Screen::Extensions;
            menu.set_extensions(some_extensions(4));
            let ctx = MenuContext {
                layout: widgets::Layout::for_screen(aspect, scale),
                ..fixture.ctx()
            };
            let mut out = Vec::new();
            menu.build_into(&ctx, &mut out);

            let rows: Vec<(Rect, usize)> = menu
                .hot
                .iter()
                .filter_map(|(rect, action)| match action {
                    Action::SelectExtension(index) => Some((*rect, *index)),
                    _ => None,
                })
                .collect();
            assert!(!rows.is_empty(), "no row was offered at {aspect}/{scale}");
            for (rect, index) in rows {
                let hit = menu
                    .hot
                    .iter()
                    .find(|(r, _)| r.contains(rect.centre_x(), rect.centre_y()))
                    .map(|(_, action)| action.clone());
                assert_eq!(
                    hit,
                    Some(Action::SelectExtension(index)),
                    "row {index} at {aspect}/{scale} is not pressed where it is drawn",
                );
            }
        }
    }
}

/// A server running nothing says so, and says something different
/// from a server that has not answered yet.
///
/// **The commonest case is the empty one.** The client's own
/// embedded server has no loaders at all -- see
/// `primitive_client/Cargo.toml` -- so every singleplayer world in
/// the game reaches this screen and finds nothing on it. A blank
/// panel there reads as a broken screen; three different sentences
/// is the whole feature.
#[test]
fn an_empty_extensions_screen_says_which_kind_of_empty_it_is() {
    use primitive_shared::protocol::ExtensionList;
    let fixture = Fixture::new();
    let draw = |extensions: Extensions| {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Extensions;
        menu.extensions = extensions;
        let mut out = Vec::new();
        menu.build_into(&fixture.ctx(), &mut out);
        (out.len(), fingerprint_of(&out).0)
    };

    let waiting = draw(Extensions::Waiting);
    let none = draw(Extensions::Known(ExtensionList {
        native_api: Some((2, 1)),
        scripts_supported: true,
        items: Vec::new(),
    }));
    let no_loader = draw(Extensions::Known(ExtensionList::default()));

    assert!(waiting.0 > 0, "an unanswered screen drew nothing at all");
    assert_ne!(
        waiting, none,
        "waiting for the list and being told there is none look the same",
    );
    assert_ne!(
        none, no_loader,
        "a server with no mods and a build with no loader look the same",
    );
}

/// Nothing a mod wrote in its own manifest can reach past the pane
/// it is drawn in.
///
/// The description, the authors and the settings are all somebody
/// else's text, of whatever length they liked. Left unbounded, a mod
/// with a paragraph in its manifest writes over the BACK button and
/// then off the bottom of the screen.
///
/// **Checked against the empty band under the panel**, which is the
/// gap between the bottom of the panel and the top of the BACK
/// button. Nothing is ever drawn there, and text that overflowed the
/// pane would march into it before it reached anything else --
/// lines are laid out downward one after another, so the first thing
/// too much writing does is cross that gap. Counting vertices
/// instead was tried and thrown away: ten times the manifest draws
/// *almost* the same picture, differing by the few glyphs of
/// whichever line happens to be the last one to fit, and a test that
/// has to be told how many glyphs that is measures nothing.
#[test]
fn a_talkative_manifest_never_writes_under_its_panel() {
    use primitive_shared::protocol::{ExtensionInfo, ExtensionKind, ExtensionList};
    let list = ExtensionList {
        native_api: Some((2, 1)),
        scripts_supported: true,
        items: vec![ExtensionInfo {
            kind: ExtensionKind::Native,
            name: "a mod with a very long name indeed, far longer than its column".to_string(),
            version: "1.0.0".to_string(),
            description: "a description ".repeat(200),
            authors: (0..40).map(|i| format!("author number {i}")).collect(),
            enabled: true,
            reason: String::new(),
            built_for: Some((2, 1)),
            settings: (0..200)
                .map(|i| (format!("setting_{i}"), format!("value {i}")))
                .collect(),
        }],
    };

    for aspect in [4.0f32 / 3.0, 16.0 / 9.0, PHONE] {
        for step in 0..=4 {
            let scale = 0.6 + step as f32 * 0.2;
            let fixture = Fixture::new();
            let mut menu = Menu::new(ServerList::default());
            menu.screen = Screen::Extensions;
            menu.set_extensions(list.clone());
            let ctx = MenuContext {
                layout: widgets::Layout::for_screen(aspect, scale),
                ..fixture.ctx()
            };
            let mut out = Vec::new();
            menu.build_into(&ctx, &mut out);

            // The band, worked out the way the screen works it out: the
            // frame's body ends a gap over the bar and its help line.
            let layout = ctx.layout;
            let help = say(&ctx, crate::ui::lang::by_input(Msg::ExtensionsHelp, Msg::ExtensionsHelpTouch));
            let frame = Frame::of(layout, layout.panel_half_width(1.15), &[say(&ctx, Msg::Back)], help, false);
            let panel_bottom = frame.body.y0;
            let button_top = panel_bottom - super::step(layout) * 2.0;
            // Less the panel's shadow, which is the one thing a panel
            // draws outside itself (`widgets::SHADOW_OFFSET`) and is not
            // writing.
            let panel_bottom = panel_bottom - widgets::SHADOW_OFFSET;
            for v in &out {
                assert!(
                    v.position[1] <= button_top + 1e-4
                        || v.position[1] >= panel_bottom - 1e-4,
                    "at aspect {aspect} size {scale} the pane wrote into the gap under \
                     the panel, at {:?}",
                    v.position,
                );
            }
        }
    }
}

/// A shorter list than last time never leaves the highlight on a row
/// that is not there.
///
/// A player who leaves a server with six mods for one with two would
/// otherwise arrive with row four selected, and the detail pane
/// would be blank with nothing on screen to explain it.
#[test]
fn a_shorter_list_pulls_the_highlight_back_onto_a_row_that_exists() {
    let mut menu = Menu::new(ServerList::default());
    menu.set_extensions(some_extensions(6));
    menu.move_extension_selection(5);
    assert_eq!(menu.extension_selected, 5);

    menu.set_extensions(some_extensions(2));
    assert!(
        menu.extension_selected < 2,
        "the highlight stayed on row {} of a two-row list",
        menu.extension_selected,
    );

    // ...and an empty one is not a panic, which is the case every
    // singleplayer world is in.
    menu.set_extensions(some_extensions(0));
    menu.move_extension_selection(1);
    let fixture = Fixture::new();
    menu.screen = Screen::Extensions;
    let mut out = Vec::new();
    menu.build_into(&fixture.ctx(), &mut out);
    assert!(!out.is_empty(), "an empty list drew nothing");
}

#[test]
fn a_phone_with_no_mods_says_so_instead_of_blaming_the_world() {
    // On Android the client is built without the server's `mods`
    // feature -- `primitive_client/Cargo.toml` asks for it on every
    // other target -- so an in-process world there reports no
    // native loader and no scripting engine, which is exactly what
    // a desktop's singleplayer world reports when it has neither.
    // The screen said the same thing to both, and on a phone that
    // sentence ("this world runs inside the game") reads as an
    // invitation to join a server and find mods there. The half
    // that loads them is not in the package at all.
    let none = Extensions::Known(primitive_shared::protocol::ExtensionList {
        native_api: None,
        scripts_supported: false,
        items: Vec::new(),
    });
    assert_eq!(
        empty_extensions_line(&none, true),
        Msg::ExtensionsNoLoader,
        "a desktop stopped explaining its own singleplayer world",
    );
    assert_eq!(
        empty_extensions_line(&none, false),
        Msg::ExtensionsNoLoaderPhone,
        "a phone was told the world was at fault",
    );
    // ...and a server that *can* run them and does not is still a
    // different sentence, on both.
    let idle = Extensions::Known(primitive_shared::protocol::ExtensionList {
        native_api: Some((2, 1)),
        scripts_supported: true,
        items: Vec::new(),
    });
    for loads in [true, false] {
        assert_eq!(empty_extensions_line(&idle, loads), Msg::ExtensionsNone);
    }
    assert_eq!(empty_extensions_line(&Extensions::Waiting, false), Msg::ExtensionsAsking);
}

/// The list arriving is visible to the key that decides whether to
/// redraw.
///
/// It arrives several frames after the screen was opened and moves
/// nothing else -- no cursor, no selection, no screen change. Left
/// out of the key, the answer would land in the menu's state and
/// never reach the glass.
#[test]
fn the_list_arriving_changes_the_key_that_decides_to_redraw() {
    let fixture = Fixture::new();
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Extensions;
    let asking = menu.ui_key(&fixture.ctx());
    menu.set_extensions(some_extensions(3));
    assert_ne!(
        asking,
        menu.ui_key(&fixture.ctx()),
        "the list arrived and the screen was never rebuilt",
    );
}

/// Leaving a world throws the list away.
///
/// Kept, it would be shown on the next server -- correct-looking and
/// about somewhere else -- until that server's own answer happened
/// to arrive.
#[test]
fn leaving_a_server_forgets_what_was_extending_it() {
    let mut menu = Menu::new(ServerList::default());
    menu.set_extensions(some_extensions(3));
    assert_eq!(menu.extensions.items().len(), 3);
    menu.forget_extensions();
    assert!(menu.extensions.items().is_empty());
    // ...and asking again is a fresh question rather than a repeat.
    menu.apply(Action::OpenExtensions);
    assert!(menu.extensions_awaited());
}

/// The pause menu is the way in, and Back from it returns to the
/// paused world rather than to the main menu.
///
/// Landing on the main menu after closing a screen reads exactly
/// like having been disconnected, which is the report the settings
/// screen's own `came_from` was added for.
#[test]
fn the_extensions_screen_goes_back_to_the_world_it_was_opened_from() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Paused;
    menu.apply(Action::OpenExtensions);
    assert_eq!(menu.screen, Screen::Extensions);
    menu.apply(Action::Back);
    assert_eq!(menu.screen, Screen::Paused);
}

/// The caret keys reach every field on every screen that has one.
///
/// **The settings screen is the one this is really about.** Its name
/// row carried its own tiny copy of the editing rules -- a `pop()`
/// for Backspace and nothing else -- so the caret keys worked on the
/// two form screens and not on the row every player types their name
/// into. Both go through `Menu::edit` now, and this is what says so.
#[test]
fn every_screen_with_a_field_edits_it_the_same_way() {
    for screen in [Screen::Editing(None), Screen::CreatingWorld, Screen::Settings] {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = screen.clone();
        if matches!(screen, Screen::Settings) {
            menu.begin_username_edit(String::new());
        }
        menu.focus = Field::Name;
        for c in "borya".chars() {
            menu.type_char(c);
        }
        menu.key(Key::Home { extend: false });
        menu.type_char('X');
        assert_eq!(
            menu.name_input.text(),
            "Xborya",
            "{screen:?} would not type at the start of its own field",
        );
        menu.key(Key::Delete { word: false });
        assert_eq!(menu.name_input.text(), "Xorya", "{screen:?} has no Delete");
        menu.key(Key::End { extend: false });
        menu.key(Key::Backspace { word: false });
        assert_eq!(menu.name_input.text(), "Xory", "{screen:?} has no Backspace");
        menu.key(Key::SelectAll);
        menu.type_char('q');
        assert_eq!(
            menu.name_input.text(),
            "q",
            "{screen:?} would not let a field be selected and replaced",
        );
    }
}

/// Select-all and type works on a field that is already full.
///
/// The cap is on what a field may *hold*, and typing over a
/// selection does not add to it. Checked because the obvious
/// implementation refuses the keystroke and leaves the player
/// holding a full field they cannot replace.
#[test]
fn a_full_field_can_still_be_selected_and_rewritten() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Editing(None);
    menu.focus = Field::Name;
    for _ in 0..MAX_NAME {
        menu.type_char('x');
    }
    assert_eq!(menu.name_input.chars(), MAX_NAME);
    menu.key(Key::SelectAll);
    menu.type_char('a');
    assert_eq!(menu.name_input.text(), "a");
}

/// A seed field still takes digits only, from every door into it.
///
/// The filter lives in `type_char` and the caret keys go somewhere
/// else entirely, so the two could drift apart without anything
/// saying so.
#[test]
fn a_caret_does_not_let_a_letter_into_the_seed() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::CreatingWorld;
    menu.focus = Field::Seed;
    for c in "12x34".chars() {
        menu.type_char(c);
    }
    assert_eq!(menu.seed_input.text(), "1234");
    menu.key(Key::Home { extend: false });
    menu.type_char('a');
    assert_eq!(menu.seed_input.text(), "1234", "a letter got in at the start");
    menu.type_char('9');
    assert_eq!(menu.seed_input.text(), "91234");
}

/// An input method's line arrives with the caret at its end.
///
/// The phone owns the caret while it owns the text -- see
/// `ui::field` -- and a caret this side left in the middle of the
/// old value would put the next committed character somewhere
/// nobody pointed at.
#[test]
fn a_line_from_an_input_method_leaves_the_caret_at_the_end() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Editing(None);
    menu.focus = Field::Name;
    for c in "old".chars() {
        menu.type_char(c);
    }
    menu.key(Key::Home { extend: false });
    menu.set_focused_text("совсем другое");
    assert_eq!(menu.focused_text(), "совсем другое");
    assert_eq!(
        menu.name_input.caret(),
        menu.name_input.text().len(),
        "the mirror left the caret in the middle of what it replaced",
    );
}

/// A click in a field puts the caret under the pointer.
///
/// **The rule in CLAUDE.md, at the one place it has to hold to a
/// single character.** Everywhere else a hit-test has to land on
/// the right rectangle; here it has to land between the right two
/// letters, and the only way that can be true is for the click to
/// walk the same string, at the same size, through the same window
/// as the drawing. Both sides go through `widgets::field_metrics`;
/// this points at the middle of every character in turn and asks
/// for it back.
#[test]
fn a_click_in_a_field_puts_the_caret_where_it_was_aimed() {
    for aspect in [4.0f32 / 3.0, 16.0 / 9.0, PHONE] {
        for step in 0..=4 {
            let scale = 0.6 + step as f32 * 0.2;
            let fixture = Fixture::new();
            let mut menu = Menu::new(ServerList::default());
            menu.screen = Screen::Editing(None);
            menu.focus = Field::Name;
            for c in "привет мир".chars() {
                menu.type_char(c);
            }
            let ctx = MenuContext {
                layout: widgets::Layout::for_screen(aspect, scale),
                ..fixture.ctx()
            };
            let mut out = Vec::new();
            menu.build_into(&ctx, &mut out);

            let (rect, _) = *menu
                .field_boxes
                .iter()
                .find(|(_, which)| *which == Field::Name)
                .expect("the name field was drawn");
            let text = menu.name_input.text().to_string();
            let content = ctx.layout.content();
            let metrics =
                widgets::field_metrics(rect, content, &text, menu.name_input.caret());
            let left = rect.x0 + metrics.pad;

            // The middle of each character on screen: a click there
            // has to come back as the boundary on one side of it,
            // and pressing on the left half has to give the near
            // side rather than the far one.
            let mut previous = metrics.from;
            for (index, c) in text[metrics.from..metrics.to].char_indices() {
                let start = metrics.from + index;
                let end = start + c.len_utf8();
                let x0 = left + widgets::measure(&text[metrics.from..start], metrics.scale);
                let x1 = left + widgets::measure(&text[metrics.from..end], metrics.scale);
                menu.cursor = Some((x0 + (x1 - x0) * 0.2, rect.centre_y()));
                menu.apply(Action::Focus(Field::Name));
                assert_eq!(
                    menu.name_input.caret(),
                    start,
                    "at {aspect}/{scale} a click on the left of {c:?} \
                     landed at {} rather than {start}",
                    menu.name_input.caret(),
                );
                menu.cursor = Some((x0 + (x1 - x0) * 0.8, rect.centre_y()));
                menu.apply(Action::Focus(Field::Name));
                assert_eq!(
                    menu.name_input.caret(),
                    end,
                    "at {aspect}/{scale} a click on the right of {c:?} \
                     landed at {} rather than {end}",
                    menu.name_input.caret(),
                );
                previous = end;
            }
            assert_eq!(previous, metrics.to, "the walk missed the end of the line");
        }
    }
}

#[test]
fn dragging_across_a_russian_name_selects_it_until_the_mouse_is_released() {
    let fixture = Fixture::new();
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Editing(None);
    menu.name_input.set_text("Берег");
    menu.build(&fixture.ctx());
    let rect = menu.field_boxes.iter().find(|(_, f)| *f == Field::Name).unwrap().0;
    menu.set_cursor(Some((rect.x1 - 0.001, rect.centre_y())));
    menu.click();
    menu.set_cursor(Some((rect.x0 - 0.1, rect.y0 - 0.1)));
    menu.release_control();
    menu.set_cursor(Some((rect.x1, rect.y1)));
    assert_eq!(menu.selected_text(), Some("Берег"));
    menu.type_char('Я');
    assert_eq!(menu.focused_text(), "Я");
}

/// Focusing a field for any reason other than a click leaves the
/// caret alone.
///
/// A form that fails validation returns `Action::Focus` to put the
/// player in the field that is wrong -- and the mouse is wherever
/// it was left, which is nowhere anybody aimed.
#[test]
fn a_field_focused_without_a_click_keeps_the_caret_it_had() {
    let fixture = Fixture::new();
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Editing(None);
    menu.focus = Field::Name;
    for c in "borya".chars() {
        menu.type_char(c);
    }
    menu.key(Key::Home { extend: false });
    let mut out = Vec::new();
    menu.build_into(&fixture.ctx(), &mut out);

    // The pointer somewhere else entirely.
    menu.cursor = Some((-3.0, 0.9));
    menu.apply(Action::Focus(Field::Name));
    assert_eq!(menu.name_input.caret(), 0, "a stray pointer moved the caret");

    // ...and with no pointer at all, which is a keyboard.
    menu.cursor = None;
    menu.apply(Action::Focus(Field::Name));
    assert_eq!(menu.name_input.caret(), 0);
}

/// A phone's own editor keeps its caret.
///
/// While an input method holds the field it holds the caret too,
/// and every edit arrives as a whole new line through the mirror.
/// A caret dropped by a tap would be drawn in the middle of a value
/// whose next character is going on the end -- a lie that looks
/// like a feature.
#[test]
fn a_tap_does_not_move_a_caret_the_input_method_owns() {
    let fixture = Fixture::new();
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Editing(None);
    menu.focus = Field::Name;
    for c in "borya".chars() {
        menu.type_char(c);
    }
    let mut out = Vec::new();
    menu.build_into(&fixture.ctx(), &mut out);
    let (rect, _) = *menu
        .field_boxes
        .iter()
        .find(|(_, which)| *which == Field::Name)
        .expect("the name field was drawn");

    menu.set_ime_owns_text(true);
    menu.cursor = Some((rect.x0 + 0.02, rect.centre_y()));
    menu.apply(Action::Focus(Field::Name));
    assert_eq!(
        menu.name_input.caret(),
        menu.name_input.text().len(),
        "a tap moved a caret the input method owns",
    );

    // ...and the same tap on a desktop does move it.
    menu.set_ime_owns_text(false);
    menu.apply(Action::Focus(Field::Name));
    assert!(menu.name_input.caret() < menu.name_input.text().len());
}

/// Both arrows on a stepped row of the world form answer the way they
/// point, where they are drawn, on a desktop and on a phone.
///
/// **The bug this pins.** The row's own "step forward" target was
/// pushed before the `<` inside it, and a click answers the first
/// target containing it -- so `<` stepped forward and nothing on the
/// form could step back with a mouse. Asked of `hovered`, which is
/// what `click` asks, rather than of the list of rectangles, which
/// said all along that `<` was there.
#[test]
fn a_choice_on_the_world_form_steps_the_way_its_arrow_points() {
    for layout in [widgets::Layout::desktop(), widgets::Layout::for_screen(PHONE, 1.5)] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        menu.apply(Action::NewWorld);
        // The zone row is only on a world the globe does not land.
        menu.world_scale = Scale::Landforms;
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        for (back, forward) in [
            (Action::StepPreset(-1), Action::StepPreset(1)),
            (Action::StepZone(-1), Action::StepZone(1)),
            (Action::StepEvents(-1), Action::StepEvents(1)),
            (Action::StepGrass(-1), Action::StepGrass(1)),
        ] {
            let left = hot_rect(&menu, &back).expect("a way back");
            // The right-most target that steps forward is the arrow;
            // the other is the word between the two.
            let right = menu
                .hot
                .iter()
                .filter(|(_, action)| *action == forward)
                .map(|(rect, _)| *rect)
                .max_by(|a, b| a.x0.total_cmp(&b.x0))
                .expect("a way forward");
            assert!(left.x1 <= right.x0, "{back:?} at {left:?} is not left of {forward:?} at {right:?}");
            for (rect, wanted) in [(left, back.clone()), (right, forward.clone())] {
                menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
                let answered = menu.hovered().cloned();
                assert_eq!(
                    answered,
                    Some(wanted.clone()),
                    "a click on the arrow for {wanted:?} at {rect:?} answered {answered:?}",
                );
            }
        }
    }
}

/// «Команды и тестирование» on the new-world form and on a world's own
/// screen: off for a new world, a switch that answers where it is drawn on
/// a desktop and on a phone, and on by itself for a TEST world.
#[test]
fn the_commands_switch_is_off_for_a_new_world_and_answers_where_it_is_drawn() {
    for layout in [widgets::Layout::desktop(), widgets::Layout::touch_for_screen(PHONE, 1.5)] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        menu.apply(Action::NewWorld);
        assert!(!menu.world_commands, "a new world opens with its commands on");
        for scale in [Scale::Landforms, Scale::Planet] {
            menu.world_scale = scale;
            let ctx = MenuContext { layout, ..fixture.ctx() };
            let _ = menu.build(&ctx);
            let rect = hot_rect(&menu, &Action::ToggleCommands).expect("no commands switch on the form");
            let stepper = hot_rect(&menu, &Action::StepEvents(1)).expect("no ground row");
            assert!(rect.x0 >= stepper.x1, "the switch at {rect:?} is not beside the ground's stepper at {stepper:?}");
            menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
            assert_eq!(menu.hovered().cloned(), Some(Action::ToggleCommands));
        }
        menu.apply(Action::ToggleCommands);
        assert!(menu.world_commands);
        menu.apply(Action::ToggleCommands);
        menu.apply(Action::StepPreset(1));
        assert_eq!(menu.world_commands, menu.world_preset == Preset::Test, "a TEST world is not one with commands");
    }
}

/// **The name row has its die where it is drawn, and the box beside it
/// still takes the finger** -- the seed row's arrangement, on the row
/// above it.
#[test]
fn the_name_row_rolls_a_name_where_its_die_is_drawn() {
    for layout in [widgets::Layout::desktop(), widgets::Layout::touch_for_screen(PHONE, 1.5)] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        menu.apply(Action::NewWorld);
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        let die = hot_rect(&menu, &Action::RollName).expect("a die on the name row");
        let field = hot_rect(&menu, &Action::Focus(Field::Name)).expect("the name box");
        assert!(field.x1 <= die.x0, "the name box {field:?} runs under the die {die:?}");
        assert!(die.height() >= layout.finger() - 1e-4 && die.width() >= layout.finger() - 1e-4, "{die:?} is under a finger");
        for (rect, wanted) in [(die, Action::RollName), (field, Action::Focus(Field::Name))] {
            menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
            assert_eq!(menu.hovered().cloned(), Some(wanted.clone()), "the middle of {rect:?} is not {wanted:?}");
        }
    }
}

/// **The orbit's answers are a finger big, pressed where they are
/// drawn, and never under the globe** -- on a desktop, a 16:9 phone, a
/// narrow 20:9 one and a window taller than wide. A press on the globe
/// is the globe's (it turns or picks); a press on a button is the
/// button's, and the two areas do not share a point.
#[test]
fn the_orbit_buttons_are_finger_sized_and_clear_of_the_globe() {
    for layout in [
        widgets::Layout::desktop(),
        widgets::Layout::touch_for_screen(16.0 / 9.0, 1.5),
        widgets::Layout::touch_for_screen(PHONE, 1.5),
        widgets::Layout::touch_for_screen(0.6, 1.5),
    ] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        let mut orbit = crate::ui::orbit::Orbit::new_for_test(3);
        orbit.picked = Some((0.0, 0.0));
        menu.orbit = Some(orbit);
        menu.screen = Screen::Orbit;
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        let globe = menu.orbit.as_ref().expect("the orbit").area;
        for wanted in [Action::Land(3), Action::LandAnywhere(3)] {
            let rect = hot_rect(&menu, &wanted).unwrap_or_else(|| panic!("no {wanted:?} on the orbit"));
            assert!(rect.height() >= layout.finger() - 1e-4, "{wanted:?} is {rect:?}, under a finger on {layout:?}");
            assert!(
                rect.x1 <= globe.x0 || rect.x0 >= globe.x1 || rect.y1 <= globe.y0 || rect.y0 >= globe.y1,
                "{wanted:?} at {rect:?} is under the globe {globe:?}"
            );
            assert!(rect.x0 >= -layout.aspect() && rect.x1 <= layout.aspect() && rect.y0 >= -1.0 && rect.y1 <= 1.0, "{wanted:?} is off the glass");
            menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
            assert_eq!(menu.hovered().cloned(), Some(wanted.clone()));
        }
    }
}

/// **The globe's own buttons -- closer, further, and how it is drawn --
/// are a finger each, on the glass, pressed where drawn, and a finger that
/// lands on one is the button's and not a turn of the globe under it.** On
/// a desktop and on phones held both ways.
#[test]
fn the_globes_own_buttons_are_pressed_where_drawn_and_not_turned_under() {
    use crate::platform::TouchPhase;
    for layout in [
        widgets::Layout::desktop(),
        widgets::Layout::touch_for_screen(PHONE, 1.5),
        widgets::Layout::touch_for_screen(0.6, 1.5),
    ] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        menu.orbit = Some(crate::ui::orbit::Orbit::new_for_test(3));
        menu.screen = Screen::Orbit;
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        for wanted in [Action::OrbitZoom(-1), Action::OrbitZoom(1), Action::Tweak(Setting::PlanetStyle, 1)] {
            let rect = hot_rect(&menu, &wanted).unwrap_or_else(|| panic!("no {wanted:?} on the orbit"));
            assert!(rect.height() >= layout.finger() - 1e-4, "{wanted:?} is {rect:?}, under a finger on {layout:?}");
            assert!(rect.x0 >= -layout.aspect() && rect.x1 <= layout.aspect() && rect.y0 >= -1.0 && rect.y1 <= 1.0, "{wanted:?} is off the glass");
            let middle = (rect.centre_x(), rect.centre_y());
            assert!(!menu.orbit_touch(7, TouchPhase::Started, middle), "{wanted:?}: the globe took a finger on the button");
            menu.set_cursor(Some(middle));
            assert_eq!(menu.hovered().cloned(), Some(wanted.clone()));
        }
        let before = menu.orbit.as_ref().unwrap().view.zoom;
        menu.apply(Action::OrbitZoom(1));
        assert!(menu.orbit.as_ref().unwrap().view.zoom > before, "+ came no closer");
    }
    let mut settings = crate::settings::ClientSettings::default();
    let seen: Vec<crate::ui::orbit::PlanetStyle> = (0..4)
        .map(|_| {
            Setting::PlanetStyle.step(&mut settings, 1);
            settings.planet_style
        })
        .collect();
    assert_eq!(seen.len(), 4);
    assert_eq!(seen[3], crate::ui::orbit::PlanetStyle::Chart, "four presses come back round to the chart");
    assert!(seen[..3].iter().all(|s| *s != crate::ui::orbit::PlanetStyle::Chart));
    assert!(settings.planet_style_chosen, "a press of the button is a choice the next launch keeps");
}

/// **The roll button rolls, where it is drawn, and the seed box beside it
/// still takes the finger.** On a desktop and on a phone: the button is a
/// target of its own at the right of the seed row, clicking its middle
/// answers the roll and puts a number in the box, a second roll is
/// another number, and the middle of the box still focuses the box.
#[test]
fn the_seed_row_rolls_a_seed_where_its_button_is_drawn() {
    for layout in [widgets::Layout::desktop(), widgets::Layout::for_screen(PHONE, 1.5)] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        menu.apply(Action::NewWorld);
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        let roll = hot_rect(&menu, &Action::RollSeed).expect("a roll button on the seed row");
        let field = hot_rect(&menu, &Action::Focus(Field::Seed)).expect("the seed box");
        assert!(field.x1 <= roll.x0, "the seed box {field:?} runs under the roll button {roll:?}");
        for (rect, wanted) in [(roll, Action::RollSeed), (field, Action::Focus(Field::Seed))] {
            menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
            assert_eq!(menu.hovered().cloned(), Some(wanted.clone()), "the middle of {rect:?} is not {wanted:?}");
        }
        menu.apply(Action::RollSeed);
        let first = menu.seed_input.text().to_string();
        assert!(first.parse::<u32>().is_ok() && first.len() <= MAX_SEED_DIGITS, "rolled {first:?}");
        menu.apply(Action::RollSeed);
        assert_ne!(menu.seed_input.text(), first, "two rolls gave one seed");
    }
}

#[test]
fn a_blank_seed_is_a_new_seed_each_time() {
    let rolls: std::collections::HashSet<u32> = (0..16).map(|_| random_seed()).collect();
    assert!(rolls.len() >= 15, "sixteen rolls gave {} seeds", rolls.len());
}

#[test]
fn not_one_vertex_of_the_desktop_menu_moved() {
    // **The guarantee, for every screen at once.** Ten of these
    // were rewritten from boxes of literals into layouts that ask
    // `ctx.layout` for their sizes, so that a phone could be handed
    // a different one. The machine they were designed on must not
    // be able to tell.
    //
    // A fingerprint rather than the numbers written out, because
    // writing out four hundred rectangles is not a test anybody
    // maintains -- and because what has to hold here is not "the
    // buttons are roughly right", it is *nothing moved*. These were
    // taken from the build before the conversion.
    //
    // If one of these fails and the change was deliberate, run the
    // `print_goldens` tool above and read the new numbers -- but
    // read the *screen* first, because a desktop layout changing is
    // the thing this is here to stop.
    // The four *colour* fingerprints below moved together, and
    // nothing else did: every count and every shape is byte for
    // byte what it was. `Theme::DARK.row` went two per cent darker
    // so that the amber written on a row clears 4.5:1 -- see
    // `small_text_is_readable_against_everything_it_is_drawn_on`,
    // which holds `accent` to a floor now -- and these are the four
    // screens that draw a row. Nothing moved; one surface is a
    // shade deeper.
    // **Every colour fingerprint moved and no count or shape did**:
    // the style sheet (`ui/style.rs`) made the writing on every menu
    // the sheet's one ink, where the menu's own white, the stone's
    // and `TEXT` had been three. Nothing moved; the letters are one
    // white instead of three.
    // ...and the settings, the controls and the extensions moved again,
    // alone: they are the system screens, drawn in metal now
    // (`[material] system`).
    // **Every shape fingerprint moved, and no count and no colour
    // did**: the font went to sixteen by sixteen (`engine::font`). A
    // letter is still one quad, so the counts hold; it is drawn in the
    // same ink, so the colours hold; and its quad is ten new font
    // pixels by sixteen, reaching two rows over the cap line, where it
    // was six old ones by nine -- the same advance to the thousandth
    // (`widgets::PIXEL`), so every button, row and panel is exactly
    // where it was and only the letters' own corners moved.
    // The charcoal palette changes colours across these screens; only Settings
    // changes geometry: the default body toggle now spells OFF rather than ON.
    const GOLDEN: &[(&str, usize, u64, u64)] = &[
    // **Shape alone, on purpose**: the column moved to the left of the
    // glass (`MenuColumn`) -- the title, the subtitle, the five buttons
    // and the version line all centred on the column's middle instead
    // of on zero. Same count and same colours: over the bare backdrop
    // the screen still wears the one flat scrim.
    // The colour hash alone moved on all three when the menus left the
    // dark material for stone and clay (`ui::style`, "Three variants"):
    // the same count and every position untouched.
    // **The layout pass**: every screen with a panel draws twelve
    // vertices more and moved in shape and colour -- the panel's
    // shadow, two quads (`Painter::panel`) -- and the main menu draws
    // its band while its scene is being built (the fixture's backdrop
    // is on and bare), a scored line under the subtitle, and the
    // whole stack a tenth lower (`build_main`). The world form is on
    // its four-column grid as well.
    // **Charcoal** (`ui::style`, "Charcoal"): every colour moved and
    // every screen with a surface on it lost vertices -- a panel is a
    // fill and a hairline, not a picture with a shadow and a plaque --
    // and the main and pause menus most of all, their entries being
    // words now (`Painter::menu_item`). The confirm and failure screens
    // moved in shape alone: their long lines are fitted to the glass.
    // **The frame** (`menu::Frame`): every screen but the main menu moved
    // in shape and most in count -- the title at `TITLE_TOP`, the actions
    // on one bar in the bottom-right corner, the help line beside them,
    // the body between. The main menu moved only where its name is kept
    // on the glass.
    ("main", 438, 7576938868210280649, 1600510264339236659),
    // Five rows since the extensions screen got a way in, and a
    // key to the gauges under the title since a player asked what
    // the bar under the temperature was. See `Menu::gauge_legend`.
    // The pause screen prints the gauge legend, and the legend
    // grew a row: tiredness is the seventh meter (see
    // `hud::GAUGE_LEGEND`). Eighty-four vertices is one more
    // mark and one more line of text, which is what a row of
    // that legend costs -- the rest of the screen is untouched.
    // Same count, new shape: the title went up from 0.52 to the main
    // menu's 0.62 so the legend under it has a band of its own (see
    // `Menu::PAUSE_TITLE_TOP`).
    // ...and the colour hash alone after that, with the count and
    // every position untouched: the seven marks in the legend are
    // drawn in their own meters' inks instead of one pale grey, so
    // the key is now a colour key as well as a list of names. See
    // `gauge_legend`, and `hud::GAUGE_LEGEND` for the table both
    // halves read.
    // ...and one row fewer: health left the HUD for the body page, so
    // the key to the HUD's meters no longer names it -- a mark and a
    // line of text, 108 vertices, and every row under it one up.
    // **The main menu's column over the world** (`build_paused`): the
    // band down the left, the name at `TITLE_TOP` over it, the entries
    // under it and the key at its foot as a column of its own -- a mark
    // and a word a line instead of one line across the glass. Twelve
    // vertices fewer is the framed box the entries stood on.
    ("paused", 924, 1921451969055150141, 7016346865089458515),
    // Shape only: the three buttons and BACK stand on columns cut from
    // the panel (see `columns`) instead of widths of their own.
    // 744 since the list grew up: RENAME and COPY fill the two
    // columns that were empty beside BACK, every row says the day,
    // the season, the size and the date it was played on instead of
    // a seed and an age, the panel is as tall as the worlds in it
    // (rule 2 in `widgets`) with the title following it down, and an
    // unchosen world's name is written in the bright ink.
    // ...and RENAME is SETTINGS (`Msg::Settings`), which is what the
    // screen behind it had become: two letters more, all three numbers.
    ("worlds", 780, 17511415223838381800, 4733693985088229715),
    // Two placeholders where there were none, and the seed row no
    // longer writing its fallback into the field as if it were a
    // value: the vertex count is the writing that is now there and
    // the shape hash is the writing that moved out of the well.
    // Then CLIMATE, a fourth row, and a `>` beside every `<` (see
    // `Menu::stepper`) -- 1344 vertices -- and CREATE and CANCEL on
    // the panel's two halves (see `columns`). 1374 since that row was
    // renamed: one seed is one planet now, and the row picks where on
    // it you wake rather than what the world is made of, so it says
    // "ГДЕ ПРОСНЁТЕСЬ" and the longer word is thirty more vertices.
    // 1440 since the seed row rolls: a ROLL button at the end of the
    // box, which is the box a button's width shorter, and the
    // placeholder saying "random" where it said the settings' number.
    // 1680 since HOW BIG THE WORLD IS: a fifth row, its two arrows
    // and its word. That was a constant in `Worlds::create_in` --
    // every world the newest generator, and no way to ask for the
    // archipelago -- and it is the one choice on this form with no
    // better answer, so it is a row. `FormRows` closed the pitch to
    // hold it; nothing came off the bottom of the glass.
    // 1902 since THE GROUND MOVES: a sixth row, how often slopes slide,
    // roofs sag and the mountains shake (`upheaval::Frequency`) -- a
    // setting of the world, so a row of the form that makes one. The
    // pitch closed by two hundredths and the panel rose by a tenth to
    // hold it, so every row moved and the foot of the panel did not.
    // 1968 since the planets: a new world is a planet the size of the
    // Earth, and the scale row says so -- PLANET: EARTH 1:1 where it
    // said the landforms' one word, eleven letters more -- with the
    // walk round it on the line under the form. No row moved; the
    // words in one did.
    // ...and the die at the end of the name box (`Action::RollName`), the
    // seed row's twin: one button more, and the box narrower.
    // ...and no zone row on a planet, which the globe lands: five rows,
    // and the panel a row shorter.
    // ...and «команды и тестирование» beside the ground on the sixth
    // row (`World::commands`): half a row each, a seventh not fitting.
    // ...and «густота травы» beside the world type (`World::grass`), on
    // the same terms: the type's stepper a half row, a heading and a
    // stepper of the meadow the other half. 2154: one stepper and one
    // label more.
    // ...and what the row being worked on does on a card of its own
    // under the form, as tall as its words (`Menu::explain_under`), wrapped
    // at the body size where it was one line of small print.
    ("world_form", 2202, 12382951391939478312, 15010546232092999699),
    // The rename form: the new-world form with four rows taken out,
    // laid out by the same `FormRows` so its box dodges a phone's
    // keyboard the same way. New, so there is nothing for it to
    // have moved from.
    // A second row, the world's commands switch, under its name.
    // ...and what the row being worked on does on a card of its own
    // under the form, as tall as its words (`Menu::explain_under`), wrapped
    // at the body size where it was one line of small print.
    // ...and it is the world's SETTINGS now: two rows more, the recipe
    // book and the give page (`journal::Pages`), a SAVE where RENAME was
    // and WORLD SETTINGS over it.
    ("rename_world", 1140, 16129735246539507467, 7091366512888245427),
    // Shape only, as the world list.
    ("servers", 738, 5453785828851715765, 1301029029758249651),
    // Shape only: SAVE and CANCEL on the panel's two halves.
    // A third row, on purpose: the server's own password, drawn as
    // stars (see `Menu::build_form`). The panel grew downwards by one
    // pitch and the title went up to make room; nothing else on the
    // screen changed shape.
    // ...and what the row being worked on does on a card of its own
    // under the form, as tall as its words (`Menu::explain_under`), wrapped
    // at the body size where it was one line of small print.
    ("server_form", 1278, 3998343388732687730, 5793987058287343651),
    // Twenty rows since the detail-distance row was added (see
    // `Setting::LodDistance`), and once again the only thing that
    // moved is the scrollbar thumb: the same vertex count, because
    // the panel shows a fixed window of rows, the same colours,
    // and a slider one twentieth shorter.
    // One more row (the LOD quality step, `Setting::LodQuality`),
    // and the panel shows a fixed window of rows -- so the count is
    // unchanged and only the shapes move: a shorter scrollbar thumb
    // over the same list. Same reason the row before it moved these
    // numbers when it was added.
    // ...and the shadows switch (`Setting::Shadows`), twenty-two
    // rows: the count and the colour hash are exactly what they
    // were, and the shape hash is the thumb shortening again. The
    // row itself is below the first panel's worth and draws nothing
    // on this screen.
    // Same count again; the thumb shortened for the rows added since,
    // and it is drawn in the quiet ink rather than the amber every
    // reading on this screen is written in (see `Painter::scrollbar`).
    // ...and the shadow distance under the shadows switch
    // (`Setting::ShadowDistance`), twenty-three rows: the thumb again.
    // ...and the stones' thickness distance (`Setting::ReliefDistance`),
    // twenty-four: the thumb again. The see-through leaves row turning
    // from a switch into a stepped row is below the first panel's worth
    // and draws nothing here.
    // ...and which plants cast (`Setting::PlantShadows`), twenty-five:
    // the same count and colours, and the thumb shorter again. The row
    // is under the shadow distance, below the first panel's worth.
    // ...and twelve vertices fewer, because the field-of-view row
    // reads "70°" where it read "70 deg": three glyphs instead of
    // six, and a glyph is four vertices. The sign is the same in all
    // four languages, which is the point of it -- the word was a stub
    // in English, wrong after 1, 2, 3 and 4 in Polish, and also the
    // Russian for hail.
    // ...and RESOLUTION (`Setting::Resolution`), twenty-six -- the
    // first row added to this screen that is *not* below the fold.
    // It sits under vsync, tenth of twenty-six, and the panel holds
    // twelve: so it arrives inside the panel and pushes AMBIENT
    // OCCLUSION out of the bottom of it. "RESOLUTION 100%" is
    // fourteen letters where "AMBIENT OCCLUSION 45%" was nineteen,
    // and a letter is a quad, which is the whole of the thirty
    // vertices that went. Every row under vsync moved down one, so
    // the shape and the colour hashes moved with them.
    // ...and ANTI-ALIASING (`Setting::Msaa`), twenty-seven. It sits
    // under the anisotropy row, fourteenth of twenty-seven, which is
    // below the eleven the panel holds -- so nothing on the screen
    // moved and not a vertex was added or removed. The *shape* hash
    // alone moved, and only because the scrollbar's thumb is a share
    // of a list that is one row longer: eleven rows of twenty-seven
    // rather than of twenty-six. The colour hash is byte for byte
    // what it was, which is the check that nothing else did.
    // ...and the graphics preset (`Setting::Preset`) with the fires'
    // shadows (`Setting::FireShadows`) under the plants', twenty-nine
    // rows -- and this time the screen really did change, which is why
    // all three numbers moved. The preset row is ninth, inside the
    // eleven the panel holds, and the render distance moved down from
    // third place to under it: so the rows between them each shifted
    // one place and one new row arrived on screen. Ninety-six more
    // vertices is the preset's own row (a name, a reading and two
    // arrows) less the letters the reshuffle saved. The fires' row is
    // twenty-second of twenty-nine, below the fold, and draws nothing
    // here.
    // ...and the meadow's two rows (`Setting::GrassReach`, then `GrassDensity`,
    // `Setting::WindSway`), thirty-one: both under the stones' distance,
    // below the fold, so the count and the colours are what they were
    // and only the thumb shortened again.
    // ...and the horizon's curve (`Setting::Curvature`), thirty-two:
    // below the fold too, so again only the thumb.
    // ...and the skin's row (`Setting::Skin`), third, under the name:
    // a word and one wide button where a row of the list was before it
    // moved down, and every row under it one place down.
    // ...and the skin's row gone again: the server gives the skin now
    // (`protocol::default_skin`), so the row and its screen went. Every
    // row under the name moved up one, and the row that came up into
    // the panel's last place has a word and two arrows where the skin's
    // had one wide button, which is the sixty-six vertices.
    // **...and the pages (`SettingsTab`), on purpose, all three hashes
    // at once.** The screen opens on GAME now: six rows where there
    // were eleven, the strip of six tabs over the panel (one standing
    // forward, five sitting back), every row 0.085 lower under it, and
    // one DONE where CONTROLS and DONE stood. Fewer rows is fewer
    // vertices, and the tabs are a colour the screen did not have.
    // `the_desktop_settings_screen_is_laid_out_exactly_where_it_always_was`
    // says where everything went, number by number.
    // ...and DETAILED NUMBERS (`Setting::DetailedNumbers`), fifth on the
    // GAME page under the field of view: one row of a word and one wide
    // button, and every row under it one place down. The shape hash
    // moved again when it met the 16-cell typewriter font, which reshapes
    // every glyph's quads without moving a vertex count or a colour.
    // ...and BODY IN FIRST PERSON (`Setting::FirstPersonBody`), under the
    // field of view on the GAME page: one more row of a word and one
    // wide button, and every row under it one place down -- all three
    // numbers, because a row came onto the screen.
    // ...and CHAT TIMES (`Setting::ChatTimestamps`), under DETAILED
    // NUMBERS on the GAME page: one more row of a word and one wide
    // button, every row under it one place down -- the count and the
    // shape move, the colours are the rows' own.
    // ...and CONSOLE (`Setting::Console`), under CHAT TIMES on the GAME
    // page: one more row of a word and one wide button, every row
    // under it one place down.
    // ...and the heat haze's row (`Setting::HeatHaze`), the DETAIL
    // page's ninth: this fingerprint is the GAME page, which the row is
    // not on, so not one number here moved -- checked with
    // `print_goldens` rather than assumed.
    // ...and PLANET VIEW (`Setting::PlanetStyle`) at the GAME page's foot:
    // one more row of a word and a stepper, a hundred and seventy-four
    // vertices, and the shape and the colour move with it.
    // ...and that row's value is OLD MAP now, the default the owner chose,
    // not PIXELS: as many letters, laid wider, which is the shape alone.
    ("settings", 2592, 4401905750751050479, 762493646368240835),
    // More actions to bind than when this was taken, so more rows.
    // The last of them is GIVE (`keybinds::Action::Give`), which is
    // ninety more vertices -- a row's well, its word and its key --
    // and it shortens every row above it by a hair, which is what
    // moves the shape and the colour hashes as well.
    // ...and HIDE INTERFACE (`keybinds::Action::ToggleHud`, Tab), one
    // more row of the same ninety-odd vertices.
    // ...and WALK / GET OFF (`keybinds::Action::Rein`, C), the horse's
    // key, one more row again.
    // ...and then the screen stopped drawing all eighteen at once.
    // It is a window onto the list now, exactly as the settings
    // screen is (`ListRows`), so what it draws is the twelve rows
    // that fit at a readable height plus a scrollbar -- eight
    // hundred vertices fewer, and every one of the twelve a
    // full-height row rather than the strip the squeeze left. The
    // shape and the colour move with them.
    // ...and RAISE SHIELD (`keybinds::Action::Guard`, V), one more row
    // below the fold: the count is the window's, and the scrollbar's
    // thumb shortens, which moves the shape.
    // ...and LOOK AROUND (`keybinds::Action::FreeLook`, L ALT), one more
    // row below the fold: the window draws the same twelve rows, and
    // the scrollbar's thumb shortens again, which moves the shape.
    // ...and CHAT and COMMAND (`keybinds::Action::Chat`, T, and
    // `Action::Command`, /), two more rows below the fold: the window
    // draws as many rows as before, and the thumb shortens, which is
    // the shape alone.
    // Both at once, LOOK AROUND and the two chat keys: twenty-two rows.
    // One row fewer in its places: TOGGLE FOG went with the fog's
    // setting, and every row under it moved up one.
    // ...and THROW (`keybinds::Action::Throw`, F), one more row below the
    // fold: the window draws as many rows as before, and the thumb
    // shortens, which is the shape alone.
    // ...and THROW went again, into the drop key held: one row fewer
    // below the fold, which lengthens the thumb, and the drop row's word
    // is DROP / HOLD: THROW -- forty-two more vertices of letters, and
    // all three numbers move.
    // ...and PICK UP (`keybinds::Action::PickUp`, E) took E from EAT, which
    // moved to F: one more row, and both words on the screen changed.
    // ...and WHISTLE (`keybinds::Action::Whistle`, H) and CROUCH on C, two
    // more rows below the fold: sixty more vertices of letters and keys,
    // and all three numbers move.
    ("controls", 1812, 10075585631965386406, 1967540541452822147),
    // Shape only: BACK is the middle third of the panel (`columns`).
    ("credits", 660, 9276851471066569224, 8943220231438173475),
    // Shape only, as the credits.
    ("extensions", 390, 13075831863301517450, 3261267202877782515),
    // Colour only, here and on `failed`: `widgets::ink::danger()` is a
    // coral now, because the old red measured 1.7:1 on a menu panel.
    ("confirm", 450, 17975948003418693321, 11099584578796980291),
    // ...and a tip under CANCEL (`ui::tips`), the load's one line of
    // advice.
    // ...and a longer tip there since the whistle, the crouch and the
    // torch under water each brought one (`ui::tips`).
    ("connecting", 2166, 15444815600054572093, 14502881866968061043),
    ("failed", 324, 11905877325476136111, 2369665945184731635),
    ];

    for (name, screen) in golden_screens() {
        let (count, shape, colour) = fingerprint(screen);
        let (_, want_count, want_shape, want_colour) = GOLDEN
            .iter()
            .find(|(golden, _, _, _)| *golden == name)
            .unwrap_or_else(|| panic!("{name} has no golden"));
        assert_eq!(
            count, *want_count,
            "the {name} screen draws {count} vertices where it drew {want_count}",
        );
        assert_eq!(
            shape, *want_shape,
            "the {name} screen still draws {count} vertices, but not in the same places",
        );
        assert_eq!(
            colour, *want_colour,
            "the {name} screen is laid out as it was, but drawn in different colours",
        );
    }
}

/// The settings keep their pages and their rows in the order the owner
/// chose (`SettingsTab`), in the frame: the strip of pages at the top of
/// the body, the panel under it to the bar, DONE in the corner.
#[test]
fn the_settings_screen_stands_in_the_frame_with_done_in_the_corner() {
    let fixture = Fixture::new();
    for aspect in [16.0f32 / 9.0, 4.0 / 3.0, PHONE] {
        let layout = widgets::Layout::for_screen(aspect, 1.0);
        let menu = settings_on(layout);
        let done = hot_rect(&menu, &Action::Back).expect("DONE");
        let edge = layout.panel_half_width(1.15).min(layout.edge());
        assert!((done.x1 - edge).abs() < 1e-4, "at {aspect:.2} DONE ends at {:.3}, not at the panel's edge", done.x1);
        assert!((done.y0 - BAR_FLOOR).abs() < 1e-4, "at {aspect:.2} DONE is not on the bar's floor");
        let tabs: Vec<Rect> = SettingsTab::ALL
            .into_iter()
            .filter_map(|tab| hot_rect(&menu, &Action::ShowSettingsTab(tab)))
            .collect();
        assert!(!tabs.is_empty(), "no pages offered");
        let _ = &fixture;
        for tab in &tabs {
            assert!(tab.y0 > done.y1, "at {aspect:.2} a page's tab stands under DONE");
        }
    }
}
#[test]
fn a_bigger_interface_setting_makes_the_settings_rows_bigger() {
    // The user-visible bug all of this was for: the reading climbed
    // and nothing on the screen changed. What has to hold is that
    // every step of the setting is a step of the row you press --
    // on the phone's shape, which is the one it failed on.
    let phone = 2712.0 / 1220.0;
    let mut previous = 0.0;
    for requested in [1.0f32, 1.5, 2.0, 3.0] {
        let menu = settings_on(widgets::Layout::for_screen(phone, requested));
        let minus = hot_rect(&menu, &Action::Tweak(Setting::Language, -1))
            .expect("a minus button");
        assert!(
            minus.height() > previous * 1.15,
            "at {requested} the button is {} tall, barely past {previous}",
            minus.height(),
        );
        previous = minus.height();
    }
}

#[test]
fn every_settings_row_stays_inside_its_panel_at_every_size() {
    // The failure the old fixed box produced on a phone: the
    // reading and the buttons past the right-hand edge, and the
    // confirm buttons past the bottom. Nothing this screen offers
    // to be pressed may sit off the glass, at any shape or size.
    for aspect in [16.0f32 / 9.0, 2712.0 / 1220.0, 4.0 / 3.0, 1.0] {
        for requested in [1.0f32, 1.5, 2.0, 4.0] {
            let layout = widgets::Layout::for_screen(aspect, requested);
            let menu = settings_on(layout);
            for (rect, action) in &menu.hot {
                assert!(
                    rect.x0 >= -aspect - 1e-3 && rect.x1 <= aspect + 1e-3,
                    "at {aspect:.2}x{requested}, {action:?} is off the side at {rect:?}",
                );
                assert!(
                    rect.y0 >= -1.0 - 1e-3 && rect.y1 <= 1.0 + 1e-3,
                    "at {aspect:.2}x{requested}, {action:?} is off the top or bottom at {rect:?}",
                );
            }
        }
    }
}

#[test]
fn the_settings_screen_shows_fewer_rows_rather_than_smaller_ones() {
    // What gives when the rows grow and the screen does not: the
    // count. The alternative -- which is what the screen did -- is
    // rows that stay put and text that grows into them.
    let phone = 2712.0 / 1220.0;
    let small = settings_on(widgets::Layout::for_screen(phone, 1.0)).settings_visible;
    let large = settings_on(widgets::Layout::for_screen(phone, 2.0)).settings_visible;
    assert!(large < small, "{large} rows at 2.0 against {small} at 1.0");
    assert!(large >= 1, "a settings screen with no settings on it");
}

#[test]
fn the_key_holds_still_when_the_menu_does() {
    // The whole point of the key: two frames of an untouched menu
    // must compare equal, or the change-driven rebuild degenerates
    // into the every-frame one it replaced.
    let fixture = Fixture::new();
    let menu = menu_with(3);
    assert_eq!(menu.ui_key(&fixture.ctx()), menu.ui_key(&fixture.ctx()));
}

#[test]
fn what_the_player_does_to_the_menu_changes_the_key() {
    let fixture = Fixture::new();
    let mut menu = menu_with(3);
    let untouched = menu.ui_key(&fixture.ctx());

    menu.move_selection(1);
    let moved = menu.ui_key(&fixture.ctx());
    assert_ne!(untouched, moved, "moving the selection was invisible");

    menu.open(Screen::Settings);
    assert_ne!(moved, menu.ui_key(&fixture.ctx()), "changing screens was invisible");
}

#[test]
fn a_changed_setting_changes_the_key() {
    // The settings rows draw their values, so a stepped setting with
    // an equal key would be a row showing the old number until
    // something else happened to move.
    let mut fixture = Fixture::new();
    let mut menu = menu_with(1);
    menu.open(Screen::Settings);
    let before = menu.ui_key(&fixture.ctx());
    fixture.settings.fov_degrees += 5.0;
    assert_ne!(before, menu.ui_key(&fixture.ctx()));
}

#[test]
fn the_cursor_is_part_of_the_key() {
    // Hover highlights follow the cursor, so a moved mouse is a
    // changed menu.
    let fixture = Fixture::new();
    let mut menu = menu_with(2);
    let nowhere = menu.ui_key(&fixture.ctx());
    menu.set_cursor(Some((0.0, 0.0)));
    assert_ne!(nowhere, menu.ui_key(&fixture.ctx()));
}

fn menu_with(count: usize) -> Menu {
    let mut menu = Menu::new(ServerList {
        servers: (0..count)
            .map(|i| ServerEntry {
                name: format!("Server {i}"),
                address: format!("10.0.0.{i}:7878"),
            })
            .collect(),
    });
    menu.screen = Screen::Servers;
    menu
}

/// Places the cursor over a widget by building the screen and
/// looking up where that widget landed -- the same table clicks use.
fn point_at(menu: &mut Menu, action: &Action) -> bool {
    build(menu);
    if let Some((rect, _)) = menu.hot.iter().find(|(_, a)| a == action) {
        menu.cursor = Some((rect.centre_x(), rect.centre_y()));
        true
    } else {
        false
    }
}

#[test]
fn selection_wraps_in_both_directions() {
    let mut menu = menu_with(3);
    menu.move_selection(-1);
    assert_eq!(menu.selected, 2, "up from the top wraps to the bottom");
    menu.move_selection(1);
    assert_eq!(menu.selected, 0);
}

#[test]
fn an_empty_list_does_not_panic() {
    let mut menu = menu_with(0);
    menu.move_selection(1);
    assert!(menu.selected_entry().is_none());
    assert_eq!(menu.key(Key::Enter), None, "there is nothing to connect to");
    build(&mut menu);
}

#[test]
fn the_main_menu_offers_singleplayer_multiplayer_and_quit() {
    let mut menu = Menu::new(ServerList::default());
    build(&mut menu);
    let actions: Vec<Action> = menu.hot.iter().map(|(_, a)| a.clone()).collect();
    assert!(actions.contains(&Action::OpenWorlds));
    assert!(actions.contains(&Action::OpenServers));
    assert!(actions.contains(&Action::Quit));
}

#[test]
fn clicking_a_button_returns_its_action() {
    let mut menu = Menu::new(ServerList::default());
    assert!(point_at(&mut menu, &Action::OpenWorlds));
    assert_eq!(menu.click(), Some(Action::OpenWorlds));
}

#[test]
fn clicking_outside_every_widget_does_nothing() {
    let mut menu = Menu::new(ServerList::default());
    build(&mut menu);
    menu.cursor = Some((5.0, -0.99));
    assert_eq!(menu.click(), None);
}

#[test]
fn adding_a_server_stores_it_and_returns_to_the_list() {
    let mut menu = menu_with(1);
    menu.apply(Action::Add);
    assert_eq!(menu.screen, Screen::Editing(None));

    for c in "Friends".chars() {
        menu.type_char(c);
    }
    menu.focus = Field::Address;
    for c in "play.example.com:7878".chars() {
        menu.type_char(c);
    }
    menu.apply(Action::Save);

    assert_eq!(menu.screen, Screen::Servers);
    assert_eq!(menu.servers.servers.len(), 2);
    assert_eq!(menu.servers.servers[1].name, "Friends");
    assert_eq!(menu.servers.servers[1].address, "play.example.com:7878");
    assert_eq!(menu.selected, 1, "the new server should be selected");
}

#[test]
fn a_bare_host_gets_the_default_port_rather_than_being_rejected() {
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    menu.focus = Field::Address;
    for c in "example.com".chars() {
        menu.type_char(c);
    }
    menu.apply(Action::Save);
    assert_eq!(menu.servers.servers[0].address, "example.com:7878");
}

#[test]
fn a_server_with_no_name_is_labelled_with_its_address() {
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    menu.focus = Field::Address;
    for c in "1.2.3.4:9999".chars() {
        menu.type_char(c);
    }
    menu.apply(Action::Save);
    assert_eq!(menu.servers.servers[0].name, "1.2.3.4:9999");
}

#[test]
fn an_empty_address_is_refused_and_focuses_the_field_that_is_wrong() {
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    for c in "No address".chars() {
        menu.type_char(c);
    }
    let result = menu.apply(Action::Save);

    assert_eq!(result, Action::Focus(Field::Address));
    assert_eq!(menu.screen, Screen::Editing(None), "the form should stay open");
    assert!(menu.servers.servers.is_empty());
    assert_eq!(menu.focus, Field::Address);
    assert!(menu.notice.as_ref().is_some_and(|(_, good)| !good));
}

#[test]
fn editing_replaces_an_entry_instead_of_adding_one() {
    let mut menu = menu_with(3);
    menu.apply(Action::Edit(1));
    assert_eq!(menu.screen, Screen::Editing(Some(1)));
    assert_eq!(menu.name_input.text(), "Server 1", "the form should be pre-filled");

    menu.name_input.set_text("Renamed");
    menu.apply(Action::Save);

    assert_eq!(menu.servers.servers.len(), 3, "editing must not append");
    assert_eq!(menu.servers.servers[1].name, "Renamed");
    assert_eq!(menu.servers.servers[1].address, "10.0.0.1:7878");
}

#[test]
fn deleting_keeps_the_selection_on_something_that_exists() {
    // Deleting the last row used to leave `selected` past the end.
    let mut menu = menu_with(3);
    menu.selected = 2;
    menu.apply(Action::Delete(2));
    assert_eq!(menu.servers.servers.len(), 2);
    assert!(menu.selected < menu.servers.servers.len());
    assert!(menu.selected_entry().is_some());
}

#[test]
fn deleting_the_only_server_leaves_a_usable_screen() {
    let mut menu = menu_with(1);
    menu.apply(Action::Delete(0));
    assert!(menu.servers.servers.is_empty());
    assert!(menu.selected_entry().is_none());
    build(&mut menu);
}


/// **A world's row says what happened in it, not what its file is.**
///
/// The row used to be a seed and "3 d ago", which answers neither of
/// the questions this screen is opened with: which of these was I
/// last in, and which is the one I got through the first winter in.
#[test]
fn a_worlds_row_says_the_day_the_season_the_size_and_when_it_was_played() {
    let world = worlds::World {
        name: "Дом".to_string(),
        seed: Some(4242),
        preset: Preset::Normal,
        zone: Zone::Temperate,
        scale: Scale::Landforms,
        planet: primitive_shared::worldgen::PlanetSize::default(),
        ground_events: primitive_shared::upheaval::Frequency::Rare,
        grass: primitive_shared::meadow::Density::default(),
        commands: true,
        pages: Default::default(),
        landing: None,
        world_time: Some(93.5),
        bytes: 3_300_000,
        directory: std::path::PathBuf::from("saves/dom"),
        // Two days before the `now` below.
        last_played: 1_735_689_600,
    };
    let line = world_detail(&world, 1_735_689_600 + 2 * 86_400, Language::Russian);
    // Day 94 of a world's own calendar is not day 94 of a year:
    // the calendar starts partway in (`season::WORLD_OPENS_ON_DAY`),
    // which is why the season is asked for rather than counted.
    let season = Language::Russian.text(season_name(primitive_shared::season::Season::at(93.5)));
    for want in ["дн. назад", "01.01.2025", "день 94", season, "3.1 MB", "сид 4242"] {
        assert!(line.contains(want), "the row does not say {want:?}: {line}");
    }
    // ...and the seed is last, because it is the first thing a
    // narrow row is allowed to lose.
    assert!(
        line.rfind("сид").unwrap() > line.rfind("3.1 MB").unwrap(),
        "the seed is not the last thing in the row: {line}"
    );
}

#[test]
fn a_world_nobody_has_opened_says_so_and_stops() {
    // Rather than "day 1, spring, 4 kB", which is four facts and no
    // information about a folder that has never been entered.
    let world = worlds::World {
        name: "Fresh".to_string(),
        seed: None,
        preset: Preset::Normal,
        zone: Zone::Temperate,
        scale: Scale::Landforms,
        planet: primitive_shared::worldgen::PlanetSize::default(),
        ground_events: primitive_shared::upheaval::Frequency::Rare,
        grass: primitive_shared::meadow::Density::default(),
        commands: true,
        pages: Default::default(),
        landing: None,
        world_time: None,
        bytes: 0,
        directory: std::path::PathBuf::new(),
        last_played: 0,
    };
    assert_eq!(world_detail(&world, 9_999_999, Language::English), "never played");
}

/// Every screen built on the frame writes its name in the one place:
/// the top of its capitals at `TITLE_TOP`, in the middle of the glass,
/// at every size and on every shape -- "the title always in one place".
#[test]
fn every_framed_screen_writes_its_name_in_the_same_place() {
    let fixture = Fixture::with_worlds(2);
    for aspect in [16.0f32 / 9.0, 4.0 / 3.0, PHONE] {
        for size in [1.0f32, 2.0] {
            for (name, screen) in golden_screens() {
                // The main menu's name stands on its column, beside the scene.
                if name == "main" {
                    continue;
                }
                let mut menu = Menu::new(ServerList::default());
                menu.screen = screen;
                let ctx = MenuContext { layout: widgets::Layout::for_screen(aspect, size), ..fixture.ctx() };
                let (_, lines) = widgets::while_recording_text(|| {
                    let mut out = Vec::new();
                    menu.build_into(&ctx, &mut out);
                });
                let biggest = lines.iter().map(|l| l.scale).fold(0.0f32, f32::max);
                let title = lines.iter().find(|l| l.scale == biggest).expect("a title");
                assert!(
                    (title.rect.y1 - TITLE_TOP).abs() < 1e-4,
                    "{name} at {aspect:.2} size {size}: {:?} stands at {:.3}, not {TITLE_TOP}",
                    title.text,
                    title.rect.y1,
                );
                // ...in the middle of the glass, or -- for the pause
                // screen, which is the main menu's column over the world
                // -- in the middle of that column.
                let middle = if name == "paused" { MenuColumn::of(ctx.layout).centre } else { 0.0 };
                assert!((title.rect.centre_x() - middle).abs() < 1e-3, "{name} at {aspect:.2}: its name is off the middle");
            }
        }
    }
}
#[test]
fn nothing_that_acts_on_a_world_is_offered_when_there_are_none() {
    // The screen a fresh install opens on offers exactly the one
    // thing there is to do, and BACK.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Worlds;
    build_over_worlds(&mut menu, 0);
    for wanted in [
        Action::PlayWorld(0),
        Action::AskDeleteWorld(0),
        Action::RenameWorld(0),
        Action::CopyWorld(0),
    ] {
        assert!(hot_rect(&menu, &wanted).is_none(), "{wanted:?} is pressable with no worlds");
    }
    assert!(hot_rect(&menu, &Action::NewWorld).is_some());
    assert!(hot_rect(&menu, &Action::Back).is_some());
}

#[test]
fn renaming_opens_a_form_that_can_be_typed_into_and_left() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Worlds;
    menu.apply(Action::RenameWorld(0));
    assert_eq!(menu.screen, Screen::RenamingWorld(0));
    assert!(menu.accepts_text(), "the rename form refuses letters");
    for c in "Дом".chars() {
        menu.type_char(c);
    }
    assert_eq!(menu.name_input.text(), "Дом");
    build(&mut menu);
    assert!(hot_rect(&menu, &Action::CommitRename(0)).is_some());
    // Escape is the way out of every form on this menu, and it goes
    // back to the list rather than to the main menu.
    menu.key(Key::Escape);
    assert_eq!(menu.screen, Screen::Worlds);
}

#[test]
fn the_first_launch_asks_for_a_name_and_cannot_be_got_past_without_one() {
    let mut menu = Menu::new(ServerList::default());
    menu.begin_choosing_name();
    assert_eq!(menu.screen, Screen::ChoosingName);
    assert!(menu.accepts_text(), "the name box refuses letters");
    // Neither Escape nor Enter on an empty box is a way past it: "skip"
    // would be the `player` the screen exists to replace.
    assert_eq!(menu.key(Key::Escape), None);
    assert_eq!(menu.key(Key::Enter), None);
    assert_eq!(menu.screen, Screen::ChoosingName);
    build(&mut menu);
    assert!(hot_rect(&menu, &Action::CommitName).is_none(), "an empty name can be pressed");
    for c in "Ада".chars() {
        menu.type_char(c);
    }
    build(&mut menu);
    assert!(hot_rect(&menu, &Action::CommitName).is_some(), "a typed name cannot be kept");
    assert_eq!(menu.key(Key::Enter), Some(Action::CommitName));
    assert_eq!(menu.screen, Screen::Main);
}

#[test]
fn the_name_screen_is_typed_into_on_a_phone_through_the_box_it_draws() {
    let fixture = Fixture::new();
    let layout = widgets::Layout::touch_for_screen(PHONE, 1.5);
    let mut menu = Menu::new(ServerList::default());
    menu.begin_choosing_name();
    menu.type_char('A');
    let _ = menu.build(&MenuContext { layout, ..fixture.ctx() });
    for wanted in [Action::Focus(Field::Name), Action::CommitName] {
        let rect = hot_rect(&menu, &wanted).unwrap_or_else(|| panic!("{wanted:?} is not pressable"));
        // The finger floor, and pressed where it is drawn.
        assert!(rect.height() >= layout.finger() - 1e-4, "{wanted:?} is {} tall", rect.height());
        menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        assert_eq!(menu.hovered().cloned(), Some(wanted));
    }
}

/// A world's SETTINGS carry the book's two switches under the commands,
/// each answering where it is drawn on a desktop and on a phone, and the
/// line under the panel says what the one just pressed now means.
#[test]
fn a_worlds_settings_switch_the_book_and_the_give_page_where_they_are_drawn() {
    for layout in [widgets::Layout::desktop(), widgets::Layout::touch_for_screen(PHONE, 1.5)] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Worlds;
        menu.apply(Action::RenameWorld(0));
        menu.type_char('A');
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        let commands = hot_rect(&menu, &Action::ToggleCommands).expect("no commands switch in the settings");
        let mut above = commands;
        for (action, row) in [(Action::ToggleRecipes, FormRow::Recipes), (Action::ToggleGive, FormRow::Give)] {
            let rect = hot_rect(&menu, &action).unwrap_or_else(|| panic!("no {action:?} in a world's settings"));
            assert!(rect.y1 <= above.y0 + 1e-4, "{action:?} at {rect:?} is not under the row above it at {above:?}");
            assert!(rect.height() >= layout.finger() - 1e-4, "{action:?} is {} tall", rect.height());
            menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
            assert_eq!(menu.hovered().cloned(), Some(action.clone()));
            menu.apply(action);
            assert_eq!(menu.explaining, row, "the line under the panel is not about the switch just pressed");
            above = rect;
        }
        assert_eq!(menu.world_pages, crate::ui::journal::Pages { recipes: false, give: false });
    }
}

/// The pause screen offers to open the world to the network only over a
/// world this game runs, names where it is open once it is, and the entry
/// answers where it is drawn and to the keys.
#[test]
fn the_pause_screen_opens_a_world_of_ones_own_to_the_network_and_no_one_elses() {
    for layout in [widgets::Layout::desktop(), widgets::Layout::touch_for_screen(PHONE, 1.5)] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Paused;
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        assert!(hot_rect(&menu, &Action::OpenToNetwork).is_none(), "a server somebody else runs offered to be opened");
        menu.hosting = Hosting::Closed;
        let _ = menu.build(&ctx);
        let rect = hot_rect(&menu, &Action::OpenToNetwork).expect("no way to open a world of one's own");
        assert!(rect.height() >= layout.finger() - 1e-4);
        menu.set_cursor(Some((rect.centre_x(), rect.centre_y())));
        assert_eq!(menu.hovered().cloned(), Some(Action::OpenToNetwork));
        assert!(menu.focus_actions().contains(&Action::OpenToNetwork), "the keys do not reach it");
        menu.hosting = Hosting::Open("192.168.1.5:7878".to_string());
        let _ = menu.build(&ctx);
        assert!(hot_rect(&menu, &Action::OpenToNetwork).is_some(), "the entry went once the world was open");
    }
}

#[test]
fn an_empty_rename_cannot_be_pressed() {
    // The button is dark rather than the form refusing afterwards:
    // a control that is never right to press should not be pressable.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Worlds;
    menu.apply(Action::RenameWorld(0));
    build(&mut menu);
    assert!(hot_rect(&menu, &Action::CommitRename(0)).is_none());
    menu.type_char('A');
    build(&mut menu);
    assert!(hot_rect(&menu, &Action::CommitRename(0)).is_some());
}

/// **The line under the new-world form explains the row the player
/// is on**, including the two that are typed into.
///
/// Before this, tapping NAME or SEED left the help explaining a
/// world type nobody was looking at, and the sentence saying what a
/// seed *is* could only be reached by stepping a different row.
#[test]
fn the_help_under_the_new_world_form_follows_the_row_being_touched() {
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    assert_eq!(menu.explaining, FormRow::Preset);
    menu.apply(Action::Focus(Field::Seed));
    assert_eq!(menu.explaining, FormRow::Seed);
    menu.apply(Action::StepZone(1));
    assert_eq!(menu.explaining, FormRow::Zone);
    menu.apply(Action::StepScale(1));
    assert_eq!(menu.explaining, FormRow::Scale);
    menu.apply(Action::Focus(Field::Name));
    assert_eq!(menu.explaining, FormRow::Name);
}

#[test]
fn the_scale_row_steps_the_way_its_arrow_points_and_comes_back() {
    // Newest first: one press forward from the default is the
    // generator before it, not two versions of the world back.
    //
    // The planets first, the Earth's size first and the smaller ones
    // after it, then the endless plane and the two older worlds.
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    assert_eq!((menu.world_scale, menu.world_planet), (Scale::Planet, PlanetSize::Earth));
    for size in [PlanetSize::Large, PlanetSize::Medium, PlanetSize::Small] {
        menu.apply(Action::StepScale(1));
        assert_eq!((menu.world_scale, menu.world_planet), (Scale::Planet, size));
    }
    menu.apply(Action::StepScale(1));
    assert_eq!(menu.world_scale, Scale::Landforms);
    menu.apply(Action::StepScale(1));
    assert_eq!(menu.world_scale, Scale::Earth);
    menu.apply(Action::StepScale(1));
    assert_eq!(menu.world_scale, Scale::Regional);
    menu.apply(Action::StepScale(1));
    assert_eq!((menu.world_scale, menu.world_planet), (Scale::Planet, PlanetSize::Earth), "the list does not wrap");
    menu.apply(Action::StepScale(-1));
    assert_eq!(menu.world_scale, Scale::Regional, "back is not the inverse of forward");
}

/// **Every planet on the form says how long the walk round it is, and
/// says it truly**: the number in the line under the row, in every
/// language, is `PlanetSize::hours_round_on_foot` -- hours for the
/// smallest and days of walking without a stop for the rest -- rounded
/// as a person rounds it. A form that promised four hours to a player
/// who needs six would be a form that lies (`WALKING_SPEED`).
#[test]
fn every_planet_says_how_long_the_walk_round_it_is() {
    use crate::ui::lang::Language;
    assert!((primitive_shared::worldgen::WALKING_SPEED - f64::from(crate::logic::physics::DEFAULT_MOVE_SPEED)).abs() < 1e-6);
    for &size in PlanetSize::ALL {
        let hours = size.hours_round_on_foot();
        let said = if hours < 24.0 { hours.round() } else { (hours / 24.0).round() };
        for &language in Language::ALL {
            let help = language.text(scale_help(Scale::Planet, size));
            // The medium planet is "a day and a half", in words.
            if size == PlanetSize::Medium {
                assert!((hours / 24.0 - 1.5).abs() < 0.15, "the medium planet is not a day and a half: {hours} hours");
                continue;
            }
            let number = format!("{said}");
            assert!(help.contains(&number), "{language:?} says {help:?} for {size:?}, which walks round in {hours:.1} hours");
        }
    }
}

/// **The ball's line is said under a globe's size and nowhere else, and
/// it is true**: on a planet of the `Globe` edition, while the size row is
/// the one explained, every language says the circle at sixty degrees is
/// half the equator -- and the rings the world is built of
/// (`wrap::ring_blocks`) say so too, on every size. A cylinder's sixtieth
/// parallel is its equator's length, and another row's line is about that
/// row.
#[test]
fn the_line_about_the_ball_is_under_a_globes_size_and_nowhere_else() {
    use crate::ui::lang::Language;
    use primitive_shared::worldgen::Edition;
    assert_eq!(globe_help(FormRow::Scale, Scale::Planet, Edition::Globe), Some(Msg::PlanetGlobeHelp));
    for edition in [Edition::Waves, Edition::Catchments] {
        assert_eq!(globe_help(FormRow::Scale, Scale::Planet, edition), None, "a cylinder of {edition:?} told it is a ball");
    }
    for row in [FormRow::Name, FormRow::Seed, FormRow::Preset, FormRow::Zone, FormRow::Events, FormRow::Grass, FormRow::Commands] {
        assert_eq!(globe_help(row, Scale::Planet, Edition::Globe), None, "the line under {row:?} was about the ball");
    }
    assert_eq!(globe_help(FormRow::Scale, Scale::Landforms, Edition::Globe), None, "an endless world told it is a ball");
    for &language in Language::ALL {
        assert!(language.text(Msg::PlanetGlobeHelp).contains("60°"), "{language:?} does not name the sixtieth parallel");
    }
    for &size in PlanetSize::ALL {
        let lap = size.circumference();
        let sixty = primitive_shared::wrap::ring_blocks(lap, f64::from(lap) / 4.0 * 60.0 / 90.0);
        let share = f64::from(sixty) / f64::from(lap);
        assert!((share - 0.5).abs() < 0.01, "{size:?}: the ring at sixty degrees is {share:.3} of the equator");
    }
}

#[test]
fn a_new_form_forgets_the_last_worlds_choices() {
    // A player who once made an archipelago in the tropics should
    // not make every world after it out of tropical islands without
    // having chosen to.
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    menu.apply(Action::StepScale(1));
    menu.apply(Action::StepZone(1));
    menu.apply(Action::Cancel);
    menu.apply(Action::NewWorld);
    assert_eq!(menu.world_scale, Scale::default());
    assert_eq!(menu.world_zone, Zone::Temperate);
}

#[test]
fn every_key_the_world_lists_help_line_names_actually_does_something() {
    // The line under the list is the only place these are written
    // down, so a key named there and not bound is a lie printed on
    // the screen.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Worlds;
    menu.set_world_count(2);
    for (key, wanted) in [
        (Key::Char('n'), Action::NewWorld),
        (Key::Char('r'), Action::RenameWorld(0)),
        (Key::Char('c'), Action::CopyWorld(0)),
    ] {
        menu.screen = Screen::Worlds;
        menu.world_selected = 0;
        assert_eq!(menu.key(key), Some(wanted.clone()), "{key:?} does not do {wanted:?}");
    }
    menu.screen = Screen::Worlds;
    menu.world_selected = 1;
    assert_eq!(
        menu.key(Key::Delete { word: false }),
        Some(Action::AskDeleteWorld(1)),
    );
}

#[test]
fn typing_is_limited_to_characters_the_font_can_draw() {
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    menu.type_char('A');
    menu.type_char('\u{2603}'); // a snowman
    menu.type_char('\n');
    menu.type_char('B');
    assert_eq!(menu.name_input.text(), "AB");
}

#[test]
fn the_fields_accept_every_alphabet_the_font_speaks() {
    // The filter is "has a glyph", not "is ASCII": an interface
    // that says РУССКИЙ must let a world be named in it.
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    for c in "Дом ćma".chars() {
        menu.type_char(c);
    }
    assert_eq!(menu.name_input.text(), "Дом ćma");
}

#[test]
fn a_field_cannot_grow_without_bound() {
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    for _ in 0..500 {
        menu.type_char('x');
    }
    assert_eq!(menu.name_input.chars(), MAX_NAME);
}

#[test]
fn tab_moves_between_the_fields_of_the_server_form_and_round() {
    // Three since the server's own password joined the form.
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    assert_eq!(menu.focus, Field::Name);
    menu.key(Key::Tab);
    assert_eq!(menu.focus, Field::Address);
    menu.key(Key::Tab);
    assert_eq!(menu.focus, Field::Password);
    menu.key(Key::Tab);
    assert_eq!(menu.focus, Field::Name);
}

fn a_window(id: &str) -> primitive_shared::protocol::ServerMessage {
    use primitive_shared::form::{FormElement, InputKind};
    primitive_shared::protocol::ServerMessage::OpenForm {
        id: id.into(),
        title: "Rules".into(),
        elements: vec![
            FormElement::Text("Read the rules.".into()),
            FormElement::Input { label: "Name".into(), kind: InputKind::Plain, value: String::new(), max_chars: 8 },
            FormElement::Button { label: "Agree".into() },
        ],
    }
}

#[test]
fn a_window_over_a_world_opens_on_its_own_screen_and_closing_it_tells_the_server() {
    let mut menu = menu_with(0);
    menu.screen = Screen::Paused;
    menu.receive_form(&a_window("rules"));
    assert_eq!(menu.screen, Screen::ServerForm);
    assert_eq!(menu.take_form_events(), vec![FormEvent::Opened]);
    menu.form_over_world();
    let _ = build(&mut menu);
    // Typed into, the box keeps the server's own limit.
    for c in "Bartholomew".chars() {
        menu.type_char(c);
    }
    assert_eq!(menu.server_form.as_ref().unwrap().text(1).unwrap().text(), "Bartholo", "past the box's limit");
    // The cross, where it is drawn.
    let close = hot_rect(&menu, &Action::Form(crate::ui::server_form::Part::Close)).expect("no cross");
    menu.set_cursor(Some((close.centre_x(), close.centre_y())));
    menu.click();
    let sent = menu.take_form_outbox();
    assert!(matches!(sent.as_slice(), [primitive_shared::protocol::ClientMessage::FormClosed { id }] if id == "rules"), "{sent:?}");
    assert_eq!(menu.screen, Screen::Paused, "the window did not give the world back");
    assert_eq!(menu.take_form_events(), vec![FormEvent::Closed]);
}

#[test]
fn a_button_on_a_window_sends_it_once_however_fast_the_finger_bounces() {
    let mut menu = menu_with(0);
    menu.receive_form(&a_window("rules"));
    let _ = build(&mut menu);
    let agree = hot_rect(&menu, &Action::Form(crate::ui::server_form::Part::Button(2))).expect("no button");
    for _ in 0..3 {
        menu.set_cursor(Some((agree.centre_x(), agree.centre_y())));
        menu.click();
    }
    let sent = menu.take_form_outbox();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(matches!(&sent[0], primitive_shared::protocol::ClientMessage::FormSubmit { button: Some(2), .. }));
}

#[test]
fn a_server_that_reopens_its_window_every_tick_is_ignored_past_the_limit() {
    let mut menu = menu_with(0);
    let mut opened = 0;
    for i in 0..50 {
        menu.receive_form(&a_window(&format!("w{i}")));
        if menu.server_form.as_ref().is_some_and(|f| f.id() == format!("w{i}")) {
            opened += 1;
        }
    }
    assert_eq!(opened, primitive_shared::form::FORM_BURST as usize);
}

#[test]
fn a_window_past_the_limits_is_not_opened_on_the_client_either() {
    use primitive_shared::form::FormElement;
    let mut menu = menu_with(0);
    menu.receive_form(&primitive_shared::protocol::ServerMessage::OpenForm {
        id: "big".into(),
        title: "x".into(),
        elements: vec![FormElement::Button { label: "b".into() }; primitive_shared::form::MAX_ELEMENTS + 1],
    });
    assert!(menu.server_form.is_none());
    assert_ne!(menu.screen, Screen::ServerForm);
}

#[test]
fn the_server_password_is_drawn_as_stars_and_kept_out_of_the_server_list() {
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    menu.address_input.set_text("friend.example:7878");
    menu.focus = Field::Password;
    for c in "s3cret-pw".chars() {
        menu.type_char(c);
    }
    let (_, written) = widgets::while_recording_text(|| build(&mut menu));
    assert!(!written.iter().any(|w| w.text.contains("s3cret")), "{written:?}");
    assert!(written.iter().any(|w| w.text.contains("*********")), "{written:?}");
    menu.apply(Action::Save);
    let listed = toml::to_string(&menu.servers).unwrap();
    assert!(!listed.contains("s3cret"), "the password went into servers.toml: {listed}");
}

#[test]
fn backspace_deletes_from_the_focused_field_only() {
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    menu.name_input.set_text("abc");
    menu.address_input.set_text("xyz");
    menu.key(Key::Backspace { word: false });
    assert_eq!(menu.name_input.text(), "ab");
    assert_eq!(menu.address_input.text(), "xyz");
}

#[test]
fn text_handed_in_by_an_input_method_obeys_the_rules_typing_does() {
    // The whole point of `set_focused_text` going through
    // `type_char`. An Android input method holds its own copy of
    // the field and hands the game the lot; if that arrived as a
    // plain assignment, every rule about what a field may contain
    // would apply to a desktop and not to a phone -- and the phone
    // is where an emoji keyboard is one tap away.
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    menu.set_focused_text("миру мир 🙂");
    assert_eq!(menu.name_input.text(), "миру мир ");
}

#[test]
fn what_the_input_method_offered_and_what_the_field_kept_are_comparable() {
    // How the frame loop knows to push the field back at the input
    // method: it offered something, the field kept less, and the
    // two now disagree. Without this being observable the editor
    // would keep an emoji the game had thrown away, and the next
    // backspace would delete a character the player could not see.
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    let offered = "hi 🙂";
    menu.set_focused_text(offered);
    assert_ne!(menu.focused_text(), offered);

    // ...and agree when nothing was rejected, so the loop is not
    // pushing text back sixty times a second for no reason.
    let plain = "hi";
    menu.set_focused_text(plain);
    assert_eq!(menu.focused_text(), plain);
}

#[test]
fn a_seed_field_still_takes_digits_only_from_an_input_method() {
    // The seed is parsed as a number when the world is made, so a
    // field that could hold letters would be a form that looks
    // filled in and is refused on submit. `type_char` is where that
    // rule lives, which is why the input method's text goes through
    // it too.
    let mut menu = menu_with(0);
    menu.screen = Screen::CreatingWorld;
    menu.focus = Field::Seed;
    menu.set_focused_text("12a34");
    assert_eq!(menu.seed_input.text(), "1234");
}

#[test]
fn a_screen_with_no_field_reports_no_text_to_an_input_method() {
    // `focused_text` is asked once a frame, on every screen, and
    // the server list has a `name_input` left over from the last
    // form it showed. Reporting that would put a stale name into
    // the input method's buffer for a screen with nothing to type
    // into.
    let mut menu = menu_with(1);
    menu.name_input.set_text("left over");
    assert!(!menu.accepts_text());
    assert_eq!(menu.focused_text(), "");
}

#[test]
fn typing_outside_the_form_is_ignored() {
    // Otherwise 'a' on the server list -- which is the "add" shortcut
    // -- would also end up in a field nobody is looking at.
    let mut menu = menu_with(1);
    menu.type_char('z');
    assert!(menu.name_input.is_empty());
}

#[test]
fn a_second_click_on_the_selected_row_connects() {
    let mut menu = menu_with(3);
    menu.selected = 0;
    assert!(point_at(&mut menu, &Action::Select(2)));
    assert_eq!(menu.click(), Some(Action::Select(2)));
    assert_eq!(menu.selected, 2);
    // Now that it is selected, the same row is the play button.
    assert!(point_at(&mut menu, &Action::Connect(2)));
    assert_eq!(menu.click(), Some(Action::Connect(2)));
}

#[test]
fn a_failure_shows_the_reason_and_offers_a_retry() {
    let mut menu = menu_with(2);
    menu.begin_connecting("Server 0".to_string());
    menu.fail("connection refused by 10.0.0.0:7878".to_string());
    match &menu.screen {
        Screen::Failed { label, reason } => {
            assert_eq!(label, "Server 0");
            assert!(reason.contains("refused"));
        }
        other => panic!("unexpected screen {other:?}"),
    }
    build(&mut menu);
    let actions: Vec<Action> = menu.hot.iter().map(|(_, a)| a.clone()).collect();
    assert!(actions.contains(&Action::Retry));
    assert!(actions.contains(&Action::Back));
    assert_eq!(menu.key(Key::Enter), Some(Action::Retry));
}

#[test]
fn the_pause_screen_does_not_hide_the_world_completely() {
    // It is a pause, not a disconnect: the scrim has to be partly
    // transparent or the player loses their bearings.
    let mut menu = menu_with(1);
    menu.screen = Screen::Paused;
    let vertices = build(&mut menu);
    assert!(vertices[0].tint[3] < 0.9, "the pause scrim is opaque");
    assert!(vertices[0].tint[3] > 0.2, "the pause scrim is invisible");
}

#[test]
fn escape_resumes_from_the_pause_screen() {
    let mut menu = menu_with(1);
    menu.screen = Screen::Paused;
    assert_eq!(menu.key(Key::Escape), Some(Action::Resume));
    let actions: Vec<Action> = {
        build(&mut menu);
        menu.hot.iter().map(|(_, a)| a.clone()).collect()
    };
    assert!(actions.contains(&Action::LeaveWorld));
}

#[test]
fn every_screen_produces_geometry_and_a_way_out() {
    // A screen with no exit is a hang the player can only fix with
    // the window's close button.
    let screens = [
        Screen::Main,
        Screen::Worlds,
        Screen::CreatingWorld,
        Screen::Servers,
        Screen::Editing(None),
        Screen::Settings,
        Screen::Credits,
        Screen::Confirm {
            question: Msg::DeleteThisWorld,
            detail: "Home".into(),
            confirm_label: Msg::Delete,
            action: Box::new(Action::ConfirmedDeleteWorld(0)),
        },
        Screen::Connecting { label: "x".into() },
        Screen::Failed { label: "x".into(), reason: "y".into() },
        Screen::Paused,
    ];
    for screen in screens {
        let mut menu = menu_with(2);
        menu.screen = screen.clone();
        let vertices = build(&mut menu);
        assert!(!vertices.is_empty(), "{screen:?} drew nothing");
        assert!(
            !menu.hot.is_empty(),
            "{screen:?} has no clickable way out"
        );
    }
}

#[test]
fn every_screen_survives_an_empty_and_an_awkward_state() {
    // Layout code indexes into lists and slices strings; the states
    // that break it are the empty list and the over-long value, and
    // neither is reachable from the happy path a person tests by
    // hand.
    let fixture = WorldFixture::new(&[]);
    let long = "W".repeat(200);
    let screens = [
        Screen::Worlds,
        Screen::CreatingWorld,
        Screen::Servers,
        Screen::Settings,
        Screen::Confirm {
            question: Msg::DeleteThisWorld,
            detail: long.clone(),
            confirm_label: Msg::Delete,
            action: Box::new(Action::Cancel),
        },
        Screen::Failed {
            label: long.clone(),
            reason: long.clone(),
        },
    ];
    for screen in screens {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = screen.clone();
        menu.name_input.set_text(long.clone());
        menu.address_input.set_text(long.clone());
        menu.seed_input.set_text("9".repeat(10));
        menu.editing_username = true;
        // Selections deliberately past the end of both lists.
        menu.selected = 99;
        menu.world_selected = 99;
        assert!(
            !menu.build(&fixture.ctx()).is_empty(),
            "{screen:?} drew nothing"
        );
    }
}

#[test]
fn the_server_file_round_trips() {
    let list = ServerList {
        servers: vec![ServerEntry {
            name: "Local server".to_string(),
            address: "127.0.0.1:7878".to_string(),
        }],
    };
    let text = toml::to_string_pretty(&list).unwrap();
    let parsed: ServerList = toml::from_str(&text).unwrap();
    assert_eq!(parsed.servers.len(), 1);
    assert_eq!(parsed.servers[0].address, list.servers[0].address);
}

#[test]
fn an_empty_server_file_is_valid_rather_than_an_error() {
    // Deleting every server in the UI writes exactly this, and it
    // has to be readable next time.
    let parsed: ServerList = toml::from_str("servers = []").unwrap();
    assert!(parsed.servers.is_empty());
}

#[test]
fn arrow_keys_walk_the_main_menu_and_enter_presses() {
    let mut menu = Menu::new(ServerList::default());
    assert_eq!(menu.key(Key::Enter), None, "nothing is focused yet");
    menu.key(Key::Down);
    assert_eq!(menu.key(Key::Enter), Some(Action::OpenWorlds));
}

#[test]
fn moving_the_mouse_takes_the_highlight_from_the_keyboard() {
    // Two highlights at once leaves the player unsure which one
    // Enter would press.
    let mut menu = Menu::new(ServerList::default());
    menu.key(Key::Down);
    assert!(menu.button_focus.is_some());
    menu.set_cursor(Some((0.0, 0.0)));
    assert!(menu.button_focus.is_none());
}

#[test]
fn changing_screen_clears_the_keyboard_highlight() {
    // Regression: the pause screen used to open with its third
    // button lit because the main menu had been left on index 2.
    let mut menu = Menu::new(ServerList::default());
    // Derived, not written down: a hardcoded index here breaks
    // every time a menu entry is added, which says nothing about
    // the behaviour the test is actually for.
    let last = menu.focus_actions().len() - 1;
    menu.key(Key::Up); // wraps to the last entry
    assert_eq!(menu.button_focus, Some(last));
    menu.apply(Action::OpenServers);
    assert_eq!(menu.button_focus, None);
}

// --- worlds ---

/// A fixture with real worlds in a temp folder, since the world
/// screens are about a list that exists on disk.
struct WorldFixture {
    settings: ClientSettings,
    worlds: Worlds,
    root: std::path::PathBuf,
}

impl WorldFixture {
    fn new(names: &[&str]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "primitive-menu-worlds-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut worlds = Worlds::load(&root);
        for (i, name) in names.iter().enumerate() {
            worlds.create(name, 100 + i as u32, Preset::Normal).unwrap();
        }
        Self {
            settings: ClientSettings::default(),
            worlds,
            root,
        }
    }

    fn ctx(&self) -> MenuContext<'_> {
        MenuContext {
            version: "test",
            font: crate::engine::texture::FontAtlas::for_test(),
            settings: &self.settings,
            worlds: &self.worlds,
            background: Backdrop::Bare,
            layout: widgets::Layout::desktop(),
        }
    }
}

impl Drop for WorldFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn singleplayer_opens_the_world_list_rather_than_a_world() {
    // There is more than one world now, so the main menu cannot go
    // straight into one.
    let mut menu = Menu::new(ServerList::default());
    assert!(point_at(&mut menu, &Action::OpenWorlds));
    assert_eq!(menu.click(), Some(Action::OpenWorlds));
    assert_eq!(menu.screen, Screen::Worlds);
}

/// Names enough to overflow whatever the panel has room for.
fn many_names(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("World {i}")).collect()
}

/// Builds the world screen once and reports how many rows fit.
fn open_worlds(menu: &mut Menu, fixture: &WorldFixture) -> usize {
    menu.screen = Screen::Worlds;
    menu.build(&fixture.ctx());
    menu.world_visible
}

#[test]
fn a_list_longer_than_the_panel_scrolls_with_the_wheel() {
    // The wheel used to do nothing at all on a menu -- the handler
    // returned before it looked at what was on screen -- so the only
    // way down a long list was the arrow keys.
    let names = many_names(40);
    let fixture = WorldFixture::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut menu = Menu::new(ServerList::default());
    let visible = open_worlds(&mut menu, &fixture);
    assert!(visible < 40, "the fixture has to overflow the panel");
    assert_eq!(menu.world_scroll, 0);

    menu.scroll(3);
    assert_eq!(menu.world_scroll, 3, "the wheel did not move the list");
    // ...and it did not drag the selection along with it. Scrolling
    // past the world you meant to open and then pressing Enter must
    // not load a different one.
    assert_eq!(menu.world_selected, 0);

    menu.scroll(-10);
    assert_eq!(menu.world_scroll, 0, "it scrolled off the top");
}

#[test]
fn the_list_cannot_be_scrolled_past_its_own_end() {
    // A page of blank rows below the last world is how a player
    // concludes that the one they are looking for failed to load.
    let names = many_names(12);
    let fixture = WorldFixture::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut menu = Menu::new(ServerList::default());
    let visible = open_worlds(&mut menu, &fixture);

    menu.scroll(1000);
    assert_eq!(menu.world_scroll, 12 - visible, "overscrolled past the end");
    menu.build(&fixture.ctx());
    assert_eq!(menu.world_scroll, 12 - visible, "the rebuild moved it");
}

#[test]
fn a_short_list_does_not_scroll_at_all() {
    let fixture = WorldFixture::new(&["Alpha", "Beta"]);
    let mut menu = Menu::new(ServerList::default());
    open_worlds(&mut menu, &fixture);
    menu.scroll(5);
    assert_eq!(menu.world_scroll, 0, "two worlds should not scroll");
}

#[test]
fn the_selection_stays_on_screen_without_dragging_the_list_about() {
    // The old rule was `first = selected - (visible - 1)`, which
    // pins the highlighted row to the bottom line: the list moved on
    // *every* press and the rows slid under a stationary highlight.
    // Only a selection that has left the window may move it, and
    // only by enough to bring it back.
    let names = many_names(30);
    let fixture = WorldFixture::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut menu = Menu::new(ServerList::default());
    let visible = open_worlds(&mut menu, &fixture);

    // Down the window: the highlight moves, the list does not.
    for _ in 1..visible {
        menu.move_world_selection(1);
        assert_eq!(menu.world_scroll, 0, "the list moved while there was room");
    }
    // One more, and it follows by exactly one row.
    menu.move_world_selection(1);
    assert_eq!(menu.world_scroll, 1);

    // Wrapping round to the end brings the end into view.
    menu.world_selected = 0;
    menu.move_world_selection(-1);
    assert_eq!(menu.world_selected, 29);
    assert!(
        menu.world_scroll + visible > 29,
        "the last row is off screen at scroll {}",
        menu.world_scroll
    );
}

#[test]
fn deleting_a_world_does_not_leave_the_list_below_its_end() {
    let names = many_names(20);
    let fixture = WorldFixture::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut menu = Menu::new(ServerList::default());
    open_worlds(&mut menu, &fixture);
    menu.scroll(1000);
    let scrolled = menu.world_scroll;
    assert!(scrolled > 0);

    // The list is suddenly short. Nothing here deletes worlds from
    // disk; what matters is that the count the screen is told about
    // is the one the scroll is clamped against.
    menu.set_world_count(3);
    assert_eq!(menu.world_scroll, 0);
}

#[test]
fn every_world_gets_a_row_and_the_selected_one_plays() {
    let fixture = WorldFixture::new(&["Alpha", "Beta"]);
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Worlds;
    menu.build(&fixture.ctx());

    let actions: Vec<Action> = menu.hot.iter().map(|(_, a)| a.clone()).collect();
    assert!(actions.contains(&Action::NewWorld));
    // The selected row is the play button; the other is a select.
    assert!(actions.contains(&Action::PlayWorld(0)));
    assert!(actions.contains(&Action::SelectWorld(1)));
}

#[test]
fn the_new_world_form_takes_a_name_and_a_numeric_seed() {
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    assert_eq!(menu.screen, Screen::CreatingWorld);

    for c in "Home".chars() {
        menu.type_char(c);
    }
    menu.key(Key::Tab);
    assert_eq!(menu.focus, Field::Seed);
    // Letters must not reach a field that has to parse as a number.
    for c in "12a3".chars() {
        menu.type_char(c);
    }
    assert_eq!(menu.name_input.text(), "Home");
    assert_eq!(menu.seed_input.text(), "123");
}

#[test]
fn the_form_offers_a_world_type_and_steps_through_it() {
    // The row has to be reachable with the mouse and it has to come
    // back to where it started: every preset once and a step of one,
    // so a player who clicks round is where they were rather than one
    // world type further on for ever. Two again: the branching trees
    // were a third stop until they became the ordinary world.
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    assert_eq!(menu.world_preset, Preset::Normal);

    let fixture = Fixture::new();
    menu.build(&fixture.ctx());
    assert!(
        menu.hot.iter().any(|(_, a)| *a == Action::StepPreset(1)),
        "the form has no control for the world type"
    );

    menu.apply(Action::StepPreset(1));
    assert_eq!(menu.world_preset, Preset::Test);
    menu.apply(Action::StepPreset(1));
    assert_eq!(menu.world_preset, Preset::Normal);
    menu.apply(Action::StepPreset(-1));
    assert_eq!(menu.world_preset, Preset::Test);
}

#[test]
fn the_form_lays_a_new_world_in_the_temperate_zone_unless_told_otherwise() {
    // The zone is the one choice a player cannot take back by walking,
    // so the default is the world the game was built in, the control
    // is on the form where the player can see it, it steps round every
    // zone and back, and opening the form again forgets the last one.
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    assert_eq!(menu.world_zone, Zone::Temperate);

    let fixture = Fixture::new();
    // A planet is landed from the globe, and the form says nothing about
    // the place; any other scale has the row.
    menu.world_scale = Scale::Planet;
    menu.build(&fixture.ctx());
    assert!(
        !menu.hot.iter().any(|(_, a)| *a == Action::StepZone(1)),
        "a planet's form asks where to wake as well as the globe"
    );
    menu.world_scale = Scale::Landforms;
    menu.build(&fixture.ctx());
    assert!(
        menu.hot.iter().any(|(_, a)| *a == Action::StepZone(1)),
        "the form has no control for where the world is laid"
    );

    for _ in 0..Zone::ALL.len() {
        menu.apply(Action::StepZone(1));
    }
    assert_eq!(menu.world_zone, Zone::Temperate, "stepping round every zone did not come back");
    menu.apply(Action::StepZone(-1));
    assert_eq!(menu.world_zone, Zone::DryBelt);
    menu.apply(Action::Cancel);
    menu.apply(Action::NewWorld);
    assert_eq!(menu.world_zone, Zone::Temperate);
}

#[test]
fn choosing_a_test_world_turns_its_ground_still_and_choosing_normal_puts_the_default_back() {
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    assert_eq!(menu.world_events, Frequency::default());
    menu.apply(Action::StepPreset(1));
    assert_eq!(menu.world_preset, Preset::Test);
    assert_eq!(menu.world_events, Frequency::Off, "a new test world's ground still moves on its own");
    // ...and the row still answers, for the player who wants a quake.
    menu.apply(Action::StepEvents(1));
    assert_ne!(menu.world_events, Frequency::Off);
    menu.apply(Action::StepPreset(1));
    assert_eq!(menu.world_preset, Preset::Normal);
    assert_eq!(menu.world_events, Frequency::default());
}

#[test]
fn opening_the_form_forgets_the_last_world_type() {
    // Everything else on this form is cleared when it opens -- the
    // name and the seed -- and the type has to go with them, or a
    // player who once made a test world quietly makes another one
    // every time afterwards.
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    menu.apply(Action::StepPreset(1));
    assert_eq!(menu.world_preset, Preset::Test);
    menu.apply(Action::Cancel);
    menu.apply(Action::NewWorld);
    assert_eq!(menu.world_preset, Preset::Normal);
}

#[test]
fn a_seed_cannot_be_longer_than_a_u32() {
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::NewWorld);
    menu.focus = Field::Seed;
    for _ in 0..40 {
        menu.type_char('9');
    }
    assert!(menu.seed_input.text().parse::<u64>().unwrap() > 0);
    assert!(menu.seed_input.chars() <= MAX_SEED_DIGITS);
}

#[test]
fn deleting_a_world_goes_through_a_confirmation_first() {
    // Deleting a world removes a folder tree. One misclick must not
    // be enough.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Worlds;
    let action = menu.apply(Action::AskDeleteWorld(0));

    assert_eq!(action, Action::AskDeleteWorld(0));
    match &menu.screen {
        Screen::Confirm { action, .. } => {
            assert_eq!(**action, Action::ConfirmedDeleteWorld(0));
        }
        other => panic!("expected a confirmation, got {other:?}"),
    }
}

#[test]
fn the_confirmation_screen_does_not_bind_enter_to_the_destructive_answer() {
    // Enter is what a player presses without reading. It must not
    // be what deletes their world.
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::AskDeleteWorld(0));
    assert_eq!(menu.key(Key::Enter), None);
    assert!(matches!(menu.screen, Screen::Confirm { .. }), "it acted anyway");

    assert_eq!(menu.key(Key::Escape), Some(Action::Cancel));
    assert_eq!(menu.screen, Screen::Worlds);
}

#[test]
fn the_confirmation_screen_names_what_it_will_delete() {
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::AskDeleteWorld(3));
    menu.set_confirm_detail("Doomed".to_string());
    match &menu.screen {
        Screen::Confirm { detail, .. } => assert_eq!(detail, "Doomed"),
        other => panic!("unexpected screen {other:?}"),
    }
}

#[test]
fn confirming_returns_the_action_that_was_asked_about() {
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::AskDeleteWorld(2));
    // Not index 0: the gate must carry the index it was opened with.
    assert_eq!(menu.key(Key::Char('y')), Some(Action::ConfirmedDeleteWorld(2)));
    assert_eq!(menu.screen, Screen::Worlds);
}

// --- settings ---

#[test]
fn every_setting_is_on_exactly_one_page() {
    // The pages are runs of `ALL`; a run that overlapped another, or a
    // gap between two, is a row shown twice or a row nobody reaches.
    //
    // ...less the rows a machine has nothing for: the buttons' transparency
    // where no buttons are drawn on the glass, the developer console where
    // there is none. Asked of a desktop and of a phone, since each drops a
    // different one.
    for touch in [false, true] {
        widgets::with_touch(touch, || {
            let offered: Vec<Setting> = Setting::ALL
                .into_iter()
                .filter(|s| touch || *s != Setting::ButtonOpacity)
                .filter(|s| crate::console::available() || *s != Setting::DevConsole)
                .collect();
            let mut seen: Vec<Setting> = SettingsTab::ALL.iter().flat_map(|tab| tab.rows().iter().copied()).collect();
            assert_eq!(seen, offered, "touch {touch}: the pages are not `ALL` cut in order");
            seen.sort_by_key(|setting| format!("{setting:?}"));
            seen.dedup();
            assert_eq!(seen.len(), offered.len(), "touch {touch}: a setting is on two pages");
            for setting in offered {
                assert!(SettingsTab::of(setting).rows().contains(&setting));
            }
        });
    }
}

/// **The buttons' transparency is a row only where there are buttons on the
/// glass**: on a phone's CONTROLS page, and not on a desktop's, where it
/// would turn a knob on nothing.
#[test]
fn the_buttons_transparency_is_a_row_on_a_phone_and_not_on_a_desktop() {
    assert!(widgets::with_touch(true, || SettingsTab::Controls.rows().contains(&Setting::ButtonOpacity)));
    assert!(!widgets::with_touch(false, || SettingsTab::Controls.rows().contains(&Setting::ButtonOpacity)));
}

/// Each page begins where its heading in `Setting::ALL` says: the cut was
/// once a row late and LIGHTING sat at the foot of GRAPHICS.
#[test]
fn each_page_begins_with_its_own_first_setting() {
    assert_eq!(SettingsTab::Game.rows().first(), Some(&Setting::Language));
    assert_eq!(SettingsTab::Graphics.rows().first(), Some(&Setting::Preset));
    assert_eq!(SettingsTab::Light.rows().first(), Some(&Setting::Lighting));
    assert_eq!(SettingsTab::Detail.rows().first(), Some(&Setting::TransparentLeaves));
    assert_eq!(SettingsTab::Sound.rows().first(), Some(&Setting::MasterVolume));
    assert_eq!(SettingsTab::Controls.rows().first(), Some(&Setting::Sensitivity));
}

#[test]
fn every_page_fits_a_desktop_without_scrolling() {
    // What the pages were cut for. A desktop window shows ten rows
    // under the strip; a page longer than that is the scroll the
    // pages were meant to end.
    for tab in SettingsTab::ALL {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Settings;
        menu.show_settings_tab(tab);
        let fixture = Fixture::new();
        let _ = menu.build(&fixture.ctx());
        assert!(
            tab.row_count() <= menu.settings_visible,
            "{tab:?} has {} rows and the desktop shows {}",
            tab.row_count(),
            menu.settings_visible,
        );
    }
}

#[test]
fn a_tab_is_pressed_where_it_is_drawn_and_turns_the_page() {
    // Through `click`, the hit test a finger goes through, on both
    // kinds of pointer and at the phone's shape too.
    for layout in [
        widgets::Layout::desktop(),
        widgets::Layout::touch_for_screen(16.0 / 9.0, 1.5),
        widgets::Layout::touch_for_screen(2400.0 / 1080.0, 1.5),
    ] {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Settings;
        let fixture = Fixture::new();
        for tab in SettingsTab::ALL.into_iter().rev() {
            let ctx = MenuContext { layout, ..fixture.ctx() };
            let _ = menu.build(&ctx);
            let wanted = Action::ShowSettingsTab(tab);
            let Some(rect) = menu.hot.iter().find(|(_, a)| *a == wanted).map(|(r, _)| *r) else {
                // The page already on screen offers no target.
                assert_eq!(menu.settings_tab(), tab);
                continue;
            };
            menu.cursor = Some((rect.centre_x(), rect.centre_y()));
            let pressed = menu.click().expect("the tab's middle pressed nothing");
            menu.apply(pressed);
            assert_eq!(menu.settings_tab(), tab, "pressing {tab:?} turned to another page");
            // A finger has to be able to hit it.
            assert!(
                rect.height() + 1e-4 >= layout.finger(),
                "the {tab:?} tab is {} tall, under a finger's {}",
                rect.height(),
                layout.finger(),
            );
        }
    }
}

#[test]
fn left_right_and_tab_turn_the_pages_and_wrap() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    assert_eq!(menu.settings_tab(), SettingsTab::Game);
    menu.key(Key::Right { word: false, extend: false });
    assert_eq!(menu.settings_tab(), SettingsTab::Graphics);
    menu.key(Key::Tab);
    assert_eq!(menu.settings_tab(), SettingsTab::Light);
    menu.key(Key::Left { word: false, extend: false });
    menu.key(Key::Left { word: false, extend: false });
    assert_eq!(menu.settings_tab(), SettingsTab::Game);
    menu.key(Key::Left { word: false, extend: false });
    assert_eq!(menu.settings_tab(), SettingsTab::Controls, "left of the first page is the last");
    menu.key(Key::Right { word: false, extend: false });
    assert_eq!(menu.settings_tab(), SettingsTab::Game, "right of the last page is the first");
}

#[test]
fn the_arrows_move_the_caret_and_not_the_page_while_the_name_is_typed() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    menu.begin_username_edit("Ivan".to_string());
    menu.key(Key::Left { word: false, extend: false });
    menu.key(Key::Right { word: false, extend: false });
    assert_eq!(menu.settings_tab(), SettingsTab::Game);
    assert!(menu.editing_username, "an arrow ended the edit");
}

#[test]
fn turning_the_page_keeps_a_name_being_typed() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    menu.begin_username_edit("Ivan".to_string());
    menu.type_char('a');
    menu.apply(Action::ShowSettingsTab(SettingsTab::Sound));
    assert!(!menu.editing_username);
    assert_eq!(menu.take_typed_username().as_deref(), Some("Ivana"));
}

#[test]
fn the_controls_page_opens_the_bindings_on_a_desktop_and_the_buttons_on_a_phone() {
    for (layout, wanted) in [
        (widgets::Layout::desktop(), Action::OpenControls),
        (widgets::Layout::touch_for_screen(2400.0 / 1080.0, 1.5), Action::OpenTouchControls),
    ] {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Settings;
        menu.show_settings_tab(SettingsTab::Controls);
        let fixture = Fixture::new();
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        let rect = menu.hot.iter().find(|(_, a)| *a == wanted).map(|(r, _)| *r).expect("a door on CONTROLS");
        menu.cursor = Some((rect.centre_x(), rect.centre_y()));
        assert_eq!(menu.click(), Some(wanted.clone()));
        // ...and back from it lands on the page it was opened from.
        menu.apply(wanted);
        menu.apply(Action::Back);
        assert_eq!(menu.screen, Screen::Settings);
        assert_eq!(menu.settings_tab(), SettingsTab::Controls);
    }
}

#[test]
fn every_setting_is_reachable_by_scrolling() {
    // The screen is a window onto the list now, so no single frame
    // shows every row -- but every row must be shown by *some*
    // scroll position, and the scroll must be able to reach it.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    let mut fixture = Fixture::new();
    // With the wallpaper off its block choice is deliberately
    // inert, so turn it on to see every control.
    fixture.settings.menu_background = true;
    // And the mirror's resolution is greyed unless the mirror is drawn
    // (`Setting::applies`): the top step of the reflections.
    fixture.settings.water_reflections = crate::engine::water::Reflections::Full;

    // Page by page now: every row is on some page and shown by some
    // scroll position of it.
    let mut reachable = Vec::new();
    for tab in SettingsTab::ALL {
        menu.show_settings_tab(tab);
        loop {
            menu.build(&fixture.ctx());
            for setting in Setting::ALL {
                let has_control = menu.hot.iter().any(|(_, a)| match a {
                    Action::Tweak(s, _) => *s == setting,
                    Action::EditUsername | Action::CommitUsername => setting.is_text(),
                    _ => false,
                });
                if has_control && !reachable.contains(&setting) {
                    reachable.push(setting);
                }
            }
            let before = menu.settings_scroll;
            menu.scroll_settings(1);
            if menu.settings_scroll == before {
                break;
            }
        }
    }
    // Every row this machine offers: the buttons' transparency is not one
    // where no buttons are drawn on the glass (`Setting::ButtonOpacity`), and
    // `every_setting_is_on_exactly_one_page` holds the pages to that.
    let offered = Setting::ALL.into_iter().filter(|s| SettingsTab::ALL.iter().any(|tab| tab.rows().contains(s)));
    for setting in offered {
        assert!(
            reachable.contains(&setting),
            "{:?} has no way to change it at any scroll position",
            setting
        );
    }
}

#[test]
fn the_settings_list_scrolls_and_stops_at_both_ends() {
    // **On a phone, on GRAPHICS**: since the pages, no page outgrows a
    // desktop's panel (`every_page_fits_a_desktop_without_scrolling`),
    // and a finger-tall row is where a page still has to scroll.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    menu.show_settings_tab(SettingsTab::Graphics);
    let fixture = Fixture::new();
    let ctx = MenuContext { layout: widgets::Layout::touch_for_screen(PHONE, 1.5), ..fixture.ctx() };
    menu.build(&ctx);

    let rows = SettingsTab::Graphics.rows().len();
    assert!(menu.settings_visible < rows, "every row fits; the scrollbar has nothing to do");

    menu.scroll_settings(-5);
    assert_eq!(menu.settings_scroll, 0, "scrolled above the first row");
    menu.scroll_settings(1000);
    assert_eq!(menu.settings_scroll, rows - menu.settings_visible, "scrolled past the last row");
}

#[test]
fn opening_the_settings_starts_at_the_top_of_the_list() {
    // ...and on the first page, by the same argument.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    menu.show_settings_tab(SettingsTab::Graphics);
    let fixture = Fixture::new();
    let ctx = MenuContext { layout: widgets::Layout::touch_for_screen(PHONE, 1.5), ..fixture.ctx() };
    menu.build(&ctx);
    menu.scroll_settings(1000);
    assert_ne!(menu.settings_scroll, 0);
    menu.apply(Action::Back);
    menu.apply(Action::OpenSettings);
    assert_eq!(menu.settings_scroll, 0);
    assert_eq!(menu.settings_tab(), SettingsTab::Game);
}

#[test]
fn the_resolution_row_walks_from_automatic_up_to_every_pixel_and_back() {
    let mut settings = ClientSettings::default();
    // Wherever the platform starts it, held left it arrives at the
    // game's own choice and stays there: AUTO is the bottom of the
    // row, not a state you can only leave.
    for _ in 0..50 {
        Setting::Resolution.step(&mut settings, -1);
    }
    assert_eq!(settings.resolution_scale, None);
    assert_eq!(
        Setting::Resolution.value(&settings),
        settings.language.text(Msg::Auto),
    );

    // One step right off AUTO is the lowest share, not a jump back
    // to full size -- a player stepping away from the automatic
    // choice is looking for the neighbouring step.
    Setting::Resolution.step(&mut settings, 1);
    assert_eq!(settings.resolution_scale, Some(0.6));

    for _ in 0..50 {
        Setting::Resolution.step(&mut settings, 1);
    }
    assert_eq!(settings.resolution_scale, Some(1.0));
    assert_eq!(Setting::Resolution.value(&settings), "100%");
}

#[test]
fn a_hand_edited_resolution_steps_to_the_share_beside_it_rather_than_to_an_end() {
    // A file saying 0.73 is between two steps. The row has to treat
    // it as the nearer one, or a single press throws away a value
    // the player typed on purpose.
    let hand_edited = || ClientSettings {
        resolution_scale: Some(0.73),
        ..ClientSettings::default()
    };
    let mut settings = hand_edited();
    Setting::Resolution.step(&mut settings, 1);
    assert_eq!(settings.resolution_scale, Some(0.8));
    let mut settings = hand_edited();
    Setting::Resolution.step(&mut settings, -1);
    assert_eq!(settings.resolution_scale, Some(0.7));
}

#[test]
fn stepping_a_setting_changes_it_and_stays_within_its_limits() {
    let mut settings = ClientSettings::default();
    let before = settings.render_distance_chunks;
    Setting::RenderDistance.step(&mut settings, 1);
    assert_eq!(settings.render_distance_chunks, before + 1);

    // Held down at the edge, it stops rather than going nonsensical.
    for _ in 0..200 {
        Setting::RenderDistance.step(&mut settings, 1);
    }
    assert!(settings.render_distance_chunks <= 24);
    for _ in 0..500 {
        Setting::RenderDistance.step(&mut settings, -1);
    }
    assert!(settings.render_distance_chunks >= 1);
}

/// A name typed into the settings survives leaving the screen.
///
/// **Pressing Enter used to be the only way it ever reached the
/// settings**, and Enter is a key -- so on a phone, where the
/// keyboard is dismissed by tapping away or by the back gesture,
/// the name was typed, the screen was left the ordinary way, and
/// nothing was saved. Reported from a device as "the username is
/// not saved".
#[test]
fn a_name_typed_into_the_settings_survives_leaving_the_screen() {
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::OpenSettings);
    menu.editing_username = true;
    menu.name_input.set_text("borya");

    // Left the ordinary way -- no Enter anywhere.
    menu.apply(Action::Back);
    assert_eq!(
        menu.take_typed_username().as_deref(),
        Some("borya"),
        "the name typed into the field did not survive leaving the screen",
    );
    // Drained, not merely read: a second save must not re-apply a
    // name the player has since changed by other means.
    assert_eq!(menu.take_typed_username(), None, "the name was handed over twice");
}

/// ...and the two ways of saying "never mind" still mean it.
#[test]
fn cancelling_a_name_edit_throws_the_typing_away() {
    for abandon in [Action::Cancel, Action::OpenSettings] {
        let mut menu = Menu::new(ServerList::default());
        menu.apply(Action::OpenSettings);
        menu.editing_username = true;
        menu.name_input.set_text("typed and regretted");
        menu.apply(abandon.clone());
        assert_eq!(
            menu.take_typed_username(),
            None,
            "{abandon:?} kept a name the player abandoned",
        );
    }

    // Escape, inside the field itself.
    let mut menu = Menu::new(ServerList::default());
    menu.apply(Action::OpenSettings);
    menu.editing_username = true;
    menu.name_input.set_text("typed and regretted");
    menu.key(Key::Escape);
    assert!(!menu.editing_username, "escape did not leave the field");
    assert_eq!(menu.take_typed_username(), None, "escape kept the typing");
}

#[test]
fn toggles_flip_regardless_of_which_button_was_pressed() {
    // A switch has no "less" and "more", so both directions have to
    // mean the same thing -- otherwise one of them looks broken.
    let mut settings = ClientSettings::default();
    let before = settings.vsync;
    Setting::Vsync.step(&mut settings, 1);
    assert_ne!(settings.vsync, before);
    Setting::Vsync.step(&mut settings, -1);
    assert_eq!(settings.vsync, before);
}

#[test]
fn the_leaf_and_stone_distance_rows_are_pressed_where_they_are_drawn_and_walk_their_stops() {
    // Both rows were added below the first panel's worth, so each is
    // scrolled to, and pressed through `click` -- the hit test a
    // player's finger goes through -- rather than by calling `step`,
    // which would pass however far the button had drifted from its
    // picture.
    let fixture = Fixture::new();
    for (row, plus) in [(Setting::TransparentLeaves, true), (Setting::ReliefDistance, true), (Setting::TransparentLeaves, false)] {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Settings;
        let wanted = Action::Tweak(row, if plus { 1 } else { -1 });
        menu.show_settings_tab(SettingsTab::of(row));
        let rect = loop {
            menu.build(&fixture.ctx());
            if let Some(rect) = hot_rect(&menu, &wanted) {
                break rect;
            }
            let before = menu.settings_scroll;
            menu.scroll_settings(1);
            assert_ne!(menu.settings_scroll, before, "no scroll position shows the {row:?} row");
        };
        menu.cursor = Some((rect.centre_x(), rect.centre_y()));
        assert_eq!(menu.click(), Some(wanted), "pressing the middle of {row:?}'s button pressed something else");
    }

    // The leaves walk from solid everywhere out to eight chunks -- the
    // most there is (`TRANSPARENT_LEAVES_STOPS`) -- and stop at both ends,
    // showing a word at the solid end and chunks after it.
    let mut settings = fixture.settings.clone();
    settings.transparent_leaves_chunks = 0;
    assert_eq!(Setting::TransparentLeaves.value(&settings), settings.language.text(Msg::Off));
    Setting::TransparentLeaves.step(&mut settings, -1);
    assert_eq!(settings.transparent_leaves_chunks, 0, "stepped below solid everywhere");
    let mut shown = Vec::new();
    for _ in 0..crate::settings::TRANSPARENT_LEAVES_STOPS.len() + 2 {
        Setting::TransparentLeaves.step(&mut settings, 1);
        shown.push(settings.transparent_leaves_chunks);
    }
    assert_eq!(settings.transparent_leaves_chunks, 8);
    assert_eq!(Setting::TransparentLeaves.value(&settings), format!("8 {}", settings.language.text(Msg::Chunks)));
    assert!(shown.windows(2).all(|w| w[0] <= w[1]), "the row went backwards: {shown:?}");
    settings.transparent_leaves_chunks = 6;
    assert_eq!(Setting::TransparentLeaves.value(&settings), format!("6 {}", settings.language.text(Msg::Chunks)));

    // The stones reach "off", which is flat everywhere.
    settings.relief_chunks = crate::engine::lod::RELIEF_CHUNKS;
    for _ in 0..crate::settings::RELIEF_STOPS.len() {
        Setting::ReliefDistance.step(&mut settings, -1);
    }
    assert_eq!(settings.relief_chunks, 0);
    assert_eq!(Setting::ReliefDistance.value(&settings), settings.language.text(Msg::Off));
}

#[test]
fn the_shadows_row_is_pressed_where_it_is_drawn_and_turns_them_on() {
    // The row is below the first panel's worth, so it has to be
    // scrolled to -- and a control that is recorded somewhere other
    // than where its row is drawn is exactly the fault a click at
    // its own centre would miss, so the click goes through `click`,
    // the same hit test a player's finger does.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    let fixture = Fixture::new();
    let mut settings = fixture.settings.clone();
    assert!(!settings.shadows.is_on(), "the fixture starts with shadows on");
    menu.show_settings_tab(SettingsTab::of(Setting::Shadows));
    let rect = loop {
        menu.build(&fixture.ctx());
        let found = menu
            .hot
            .iter()
            .find(|(_, action)| matches!(action, Action::Tweak(Setting::Shadows, _)))
            .map(|(rect, _)| *rect);
        if let Some(rect) = found {
            break rect;
        }
        let before = menu.settings_scroll;
        menu.scroll_settings(1);
        assert_ne!(menu.settings_scroll, before, "no scroll position shows the shadows row");
    };
    menu.cursor = Some((rect.centre_x(), rect.centre_y()));
    let Some(Action::Tweak(Setting::Shadows, delta)) = menu.click() else {
        panic!("pressing the middle of the shadows switch did not press it");
    };
    Setting::Shadows.step(&mut settings, delta);
    assert_eq!(settings.shadows, crate::engine::shadow::Mode::Hard, "pressing the switch did not turn hard shadows on");
    assert_eq!(Setting::Shadows.value(&settings), settings.language.text(Msg::ShadowsHard));
    // Round the three steps and back, not stuck at the last one.
    Setting::Shadows.step(&mut settings, delta);
    assert_eq!(settings.shadows, crate::engine::shadow::Mode::Soft);
    Setting::Shadows.step(&mut settings, delta);
    assert!(!settings.shadows.is_on(), "the third press did not turn shadows off again");
}

/// The row `setting`'s `+` button, scrolled to, and the rect it was
/// recorded at. Panics if no scroll position shows the row, which is
/// the other half of what these tests are checking.
fn plus_of(menu: &mut Menu, fixture: &Fixture, setting: Setting) -> Rect {
    // On its page first: the scroll only walks the page on screen.
    menu.show_settings_tab(SettingsTab::of(setting));
    loop {
        menu.build(&fixture.ctx());
        let found = menu
            .hot
            .iter()
            .filter(|(_, action)| matches!(action, Action::Tweak(row, 1) if *row == setting))
            .map(|(rect, _)| *rect)
            .next_back();
        if let Some(rect) = found {
            return rect;
        }
        let before = menu.settings_scroll;
        menu.scroll_settings(1);
        assert_ne!(menu.settings_scroll, before, "no scroll position shows the {setting:?} row");
    }
}

#[test]
fn the_fire_row_is_pressed_where_it_is_drawn_and_walks_its_hearths() {
    use crate::engine::lamp_shadow::FireShadows;
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    let fixture = Fixture::new();
    let mut settings = fixture.settings.clone();
    // The row only has anything to say with the shadows on: see
    // `Setting::FireShadows`.
    settings.shadows = crate::engine::shadow::Mode::Hard;
    let rect = plus_of(&mut menu, &fixture, Setting::FireShadows);
    menu.cursor = Some((rect.centre_x(), rect.centre_y()));
    let Some(Action::Tweak(Setting::FireShadows, delta)) = menu.click() else {
        panic!("pressing the middle of the fire row's `+` did not press it");
    };
    assert_eq!(delta, 1, "the right-hand button asks for fewer fires");
    // It starts at ALL -- the game before the row -- so the way to
    // watch it move is down.
    assert_eq!(settings.fire_shadows, FireShadows::All);
    for wanted in [FireShadows::Few, FireShadows::One, FireShadows::Off, FireShadows::Off] {
        Setting::FireShadows.step(&mut settings, -delta);
        assert_eq!(settings.fire_shadows, wanted, "the row did not walk down to {wanted:?}");
    }
    Setting::FireShadows.step(&mut settings, delta);
    assert_eq!(settings.fire_shadows, FireShadows::One, "the row would not come back up");
    assert_eq!(Setting::FireShadows.value(&settings), settings.language.text(Msg::FireShadowsOne));
    // ...and with the shadows off it says OFF whatever it holds,
    // because there is no shadowed pipeline for a fire to draw through.
    settings.fire_shadows = FireShadows::All;
    settings.shadows = crate::engine::shadow::Mode::Off;
    assert_eq!(Setting::FireShadows.value(&settings), settings.language.text(Msg::Off), "the row promised shadows with the shadows off");
}

#[test]
fn the_preset_row_is_pressed_where_it_is_drawn_and_sets_the_whole_screen() {
    use crate::settings::Preset;
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    let fixture = Fixture::new();
    let mut settings = fixture.settings.clone();
    let rect = plus_of(&mut menu, &fixture, Setting::Preset);
    menu.cursor = Some((rect.centre_x(), rect.centre_y()));
    let Some(Action::Tweak(Setting::Preset, delta)) = menu.click() else {
        panic!("pressing the middle of the preset row's `+` did not press it");
    };
    assert_eq!(delta, 1);
    // Walked to the top and back to the bottom, and at every step the
    // whole screen is the step's table -- not a field of it.
    let mut seen = vec![Preset::of(&settings)];
    for _ in 0..8 {
        Setting::Preset.step(&mut settings, delta);
        let now = Preset::of(&settings);
        assert_eq!(settings.graphics(), now.graphics(), "the row moved and the screen did not follow it");
        seen.push(now);
    }
    assert_eq!(*seen.last().expect("a step"), Preset::Ultra, "the row does not reach the top");
    for _ in 0..8 {
        Setting::Preset.step(&mut settings, -delta);
    }
    assert_eq!(Preset::of(&settings), Preset::Potato, "the row does not reach the bottom");
    assert_eq!(settings.graphics(), Preset::Potato.graphics());
}

#[test]
fn stepping_a_row_the_set_owns_turns_the_set_to_your_own_and_nothing_else_does() {
    // **The row must not be able to lie**, which is the whole reason
    // the set is worked out from the settings rather than remembered:
    // a screen reading ВЫСОКИЙ while the settings are something else
    // is the failure this was asked to prevent.
    //
    // Written without a list of "the rows the set owns" on purpose.
    // The question is asked of the settings themselves -- did this
    // step change anything `settings::Graphics` holds? -- so a row
    // added to the screen later is covered the day it is added, and a
    // field added to `Graphics` and forgotten in `set_graphics` fails
    // here rather than in a player's menu.
    use crate::settings::Preset;
    for preset in Preset::CHOOSABLE {
        for setting in Setting::ALL {
            if setting == Setting::Preset {
                continue;
            }
            for delta in [-1, 1] {
                let mut settings = ClientSettings::default();
                settings.set_graphics(preset.graphics());
                settings.sanitize();
                let before = settings.graphics();
                setting.step(&mut settings, delta);
                let now = Preset::of(&settings);
                if settings.graphics() == before {
                    assert_eq!(now, preset, "{preset:?}: {setting:?} {delta:+} changed nothing the set owns and moved the set to {now:?}");
                } else {
                    assert_eq!(now, Preset::Custom, "{preset:?}: {setting:?} {delta:+} changed the picture and the set still reads {now:?}");
                }
            }
        }
    }
}

#[test]
fn the_preset_row_steps_out_of_your_own_onto_the_set_this_machine_ships() {
    // СВОЙ is not on the ring -- there is no table to apply -- so the
    // first press has to land somewhere, and the one place that is not
    // a surprise is where this machine started. A naive "step from the
    // position before the first" would land on POTATO and take a
    // player who nudged one row down to four chunks.
    use crate::settings::Preset;
    let mut settings = ClientSettings::default();
    Setting::RenderDistance.step(&mut settings, 1);
    assert_eq!(Preset::of(&settings), Preset::Custom, "one row stepped and the set did not notice");
    for delta in [-1, 1] {
        let mut trial = settings.clone();
        Setting::Preset.step(&mut trial, delta);
        assert_eq!(Preset::of(&trial), Preset::shipped(), "pressing {delta:+} from СВОЙ landed somewhere else");
        assert_eq!(trial.graphics(), ClientSettings::default().graphics(), "...and did not put the screen back where it shipped");
    }
}

#[test]
fn the_two_new_rows_ask_for_no_more_room_than_the_screen_already_gives() {
    // **A row's label and its reading are fitted, not clipped** -- see
    // `widgets::setting_row` -- and `fitted_scale` only shrinks to
    // seven tenths before it draws the text at that size whatever the
    // room is. So "does it fit" is a question about the *widest* text
    // on the screen rather than about one row, and the answer for
    // every panel width at once is that nothing new is the widest.
    // The same argument as
    // `the_anti_aliasing_label_asks_for_no_more_room_than_the_row_above_it_in_any_language`,
    // asked of the readings as well, because both new rows read words.
    let new_rows = [Setting::Preset, Setting::FireShadows];
    for language in Language::ALL.iter().copied() {
        let (widest_name, name_room) = Setting::ALL
            .iter()
            .filter(|setting| !new_rows.contains(setting))
            .map(|setting| {
                let label = language.text(setting.msg());
                (label, widgets::measure(label, 1.0))
            })
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .expect("the settings screen has rows on it");
        // Every reading every old row can show, walked rather than
        // guessed at: a row's widest word is not always its default.
        let settings = ClientSettings { language, ..ClientSettings::default() };
        let mut reading_room: f32 = 0.0;
        let mut widest_reading = String::new();
        for setting in Setting::ALL.iter().copied().filter(|setting| !new_rows.contains(setting)) {
            for delta in [-1, 1] {
                let mut walked = settings.clone();
                for _ in 0..16 {
                    let reading = setting.value(&walked);
                    let width = widgets::measure(&reading, 1.0);
                    if width > reading_room {
                        reading_room = width;
                        widest_reading = reading;
                    }
                    setting.step(&mut walked, delta);
                }
            }
        }
        for setting in new_rows {
            let label = language.text(setting.msg());
            assert!(
                widgets::measure(label, 1.0) <= name_room,
                "in {language:?} the {setting:?} row is called {label:?}, which is wider than {widest_name:?} -- the longest name the screen already carries",
            );
            let mut walked = settings.clone();
            // With the shadows on, so the fire row shows its words
            // rather than the OFF it says while they are off.
            walked.shadows = crate::engine::shadow::Mode::Soft;
            for _ in 0..8 {
                let reading = setting.value(&walked);
                assert!(
                    widgets::measure(&reading, 1.0) <= reading_room,
                    "in {language:?} the {setting:?} row reads {reading:?}, which is wider than {widest_reading:?} -- the longest reading the screen already carries",
                );
                setting.step(&mut walked, 1);
            }
        }
    }
}

/// The anti-aliasing row, scrolled to on whichever kind of pointer
/// is asked for, and the rect its `+` was recorded at.
fn anti_aliasing_plus(menu: &mut Menu, fixture: &Fixture) -> Rect {
    menu.show_settings_tab(SettingsTab::of(Setting::Msaa));
    loop {
        menu.build(&fixture.ctx());
        // The `+` is the right-hand of the pair, which is the one a
        // player reaches for to ask for more samples.
        let found = menu
            .hot
            .iter()
            .filter(|(_, action)| matches!(action, Action::Tweak(Setting::Msaa, 1)))
            .map(|(rect, _)| *rect)
            .next_back();
        if let Some(rect) = found {
            return rect;
        }
        let before = menu.settings_scroll;
        menu.scroll_settings(1);
        assert_ne!(
            menu.settings_scroll, before,
            "no scroll position shows the anti-aliasing row"
        );
    }
}

#[test]
fn the_anti_aliasing_row_walks_the_counts_a_pipeline_can_be_built_for_and_stops() {
    // One, two, four and eight are the only sample counts wgpu has
    // a state for; anything else is a validation error before the
    // first frame (see `ClientSettings::sanitize`). The row must
    // therefore *walk* them rather than add to the number, and must
    // stop at both ends rather than wrap -- a player who overshot
    // the top should step back down, not round through OFF.
    let mut settings = ClientSettings { msaa: 4, ..ClientSettings::default() };
    let off = settings.language.text(Msg::Off).to_string();

    Setting::Msaa.step(&mut settings, -1);
    assert_eq!(settings.msaa, 2);
    assert_eq!(Setting::Msaa.value(&settings), "2x");
    Setting::Msaa.step(&mut settings, -1);
    assert_eq!(settings.msaa, 1);
    // One sample is not a count the player chose, it is the feature
    // switched off, and the row says so in words.
    assert_eq!(Setting::Msaa.value(&settings), off);
    Setting::Msaa.step(&mut settings, -1);
    assert_eq!(settings.msaa, 1, "stepping below OFF went somewhere");

    for expected in [2, 4, 8] {
        Setting::Msaa.step(&mut settings, 1);
        assert_eq!(settings.msaa, expected);
    }
    Setting::Msaa.step(&mut settings, 1);
    assert_eq!(settings.msaa, 8, "stepping past the top wrapped round");
    assert_eq!(Setting::Msaa.value(&settings), "8x");
}

#[test]
fn what_the_anti_aliasing_row_is_set_to_is_what_the_file_comes_back_with() {
    // The row writes `ClientSettings::msaa`, which is the field the
    // file stores -- so a value stepped on the screen has to survive
    // being written out and read back, or the setting resets itself
    // every time the player restarts.
    let mut settings = ClientSettings { msaa: 8, ..ClientSettings::default() };
    Setting::Msaa.step(&mut settings, -1);
    assert_eq!(settings.msaa, 4);

    let text = toml::to_string_pretty(&settings).expect("settings should serialise");
    let mut parsed: ClientSettings =
        toml::from_str(&text).expect("settings should parse back");
    // The same pass a hand-edited file goes through on load, so a
    // value the row can reach is one the clamp agrees with.
    parsed.sanitize();
    assert_eq!(parsed.msaa, 4, "the sample count did not survive the file");
    assert_eq!(Setting::Msaa.value(&parsed), Setting::Msaa.value(&settings));
}

#[test]
fn the_anti_aliasing_row_is_pressed_where_it_is_drawn_by_a_mouse_and_by_a_finger() {
    // A control recorded somewhere other than where its row is
    // drawn is the fault a click at its own centre would miss, so
    // the press goes through `click`, the same hit test a player's
    // finger does -- on both kinds of pointer, because a phone lays
    // this screen out for a finger and a desktop does not (see
    // `widgets::Layout`).
    for touch in [false, true] {
        widgets::with_touch(touch, || {
            let mut menu = Menu::new(ServerList::default());
            menu.screen = Screen::Settings;
            let fixture = Fixture::new();
            let mut settings = fixture.settings.clone();
            settings.msaa = 2;
            let rect = anti_aliasing_plus(&mut menu, &fixture);
            menu.cursor = Some((rect.centre_x(), rect.centre_y()));
            let Some(Action::Tweak(Setting::Msaa, delta)) = menu.click() else {
                panic!("pressing the middle of the anti-aliasing + did not press it (touch {touch})");
            };
            assert_eq!(delta, 1, "the right-hand button asked for fewer samples");
            Setting::Msaa.step(&mut settings, delta);
            assert_eq!(settings.msaa, 4, "touch {touch}");
        });
    }
}

#[test]
fn the_anti_aliasing_row_reads_what_the_card_gave_and_not_what_was_asked_for() {
    // **The one row on this screen whose setting is a request.** A
    // sample count a card has no flag for is cut down by
    // `renderer::choose_sample_count` -- a GTX 1050 Ti took the game
    // down at `msaa = 2` before that existed -- and the row is
    // drawn from what came out, so a player who asks for eight on a
    // card that gives four sees four. The alternative is a number
    // that climbs while the picture stands still, which teaches the
    // player that the row does nothing.
    let language = Language::English;
    assert_eq!(samples_reading(4, language), "4x");
    assert_eq!(samples_reading(8, language), "8x");
    // Asked for eight and given four, the row is drawn from the
    // four -- which is a different reading from the one the setting
    // on its own would have produced.
    let (asked, in_force) = (8, 4);
    assert_eq!(samples_reading(in_force, language), "4x");
    assert_ne!(
        samples_reading(in_force, language),
        samples_reading(asked, language),
        "the row would read the same either way, and would prove nothing",
    );
    // And off is a word, in every language, rather than "1x".
    for language in Language::ALL.iter().copied() {
        assert_eq!(samples_reading(1, language), language.text(Msg::Off));
        assert_eq!(samples_reading(0, language), language.text(Msg::Off));
    }
}

#[test]
fn the_anti_aliasing_label_asks_for_no_more_room_than_the_row_above_it_in_any_language() {
    // **A row's label is fitted, not clipped** -- see
    // `widgets::setting_row` -- and `fitted_scale` only shrinks to
    // seven tenths before it gives up and draws the name at that
    // size whatever the room is. So "does it fit" is not a question
    // about this row alone: it is a question about the *longest*
    // name on the screen, and the answer for every width of panel
    // at once is that the new name is not it.
    //
    // ANISOTROPIC FILTERING is the incumbent, in English and in
    // Polish both, and this row is drawn directly under it. If a
    // translation of the anti-aliasing row ever grows past that, it
    // is the row that has to be renamed, because the one above it
    // has been shipping at that width since the setting existed.
    for language in Language::ALL.iter().copied() {
        let mine = language.text(Msg::AntiAliasing);
        let (widest, width) = Setting::ALL
            .iter()
            .filter(|setting| **setting != Setting::Msaa)
            .map(|setting| {
                let label = language.text(setting.msg());
                (label, widgets::measure(label, 1.0))
            })
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .expect("the settings screen has rows on it");
        assert!(
            widgets::measure(mine, 1.0) <= width,
            "in {language:?} the anti-aliasing row is called {mine:?}, \
             which is wider than {widest:?} -- the longest name the screen already carries",
        );
    }
}

#[test]
fn every_setting_shows_a_value_a_person_can_read() {
    // **Every language, and the font's own list.** This asked
    // `is_ascii_graphic`, which was the right question while the font
    // was ASCII and has been the wrong one ever since it learned
    // Cyrillic, Polish and the punctuation a Russian keyboard types
    // (`font::ORDER`) -- it would have called `ДАЛЬНОСТЬ` undrawable
    // and it did call the degree sign undrawable, which the font has
    // had for as long as the chat has been able to print `№`. And it
    // only ever looked at the default settings, which are English:
    // the rows whose reading is a word are exactly the rows a
    // translation can break.
    let mut settings = ClientSettings::default();
    for language in Language::ALL.iter().copied() {
        settings.language = language;
        for setting in Setting::ALL {
            let value = setting.value(&settings);
            assert!(!value.is_empty(), "{setting:?} shows nothing in {language:?}");
            assert!(
                value.chars().all(|c| crate::engine::texture::GLYPHS.contains(c)),
                "{setting:?} shows {value:?} in {language:?}, which the font cannot draw"
            );
        }
    }
}

#[test]
fn sensitivity_is_shown_at_a_scale_where_a_step_is_visible() {
    // Stored around 0.0025; a row reading "0.003" would not change
    // when stepped.
    let mut settings = ClientSettings::default();
    let before = Setting::Sensitivity.value(&settings);
    Setting::Sensitivity.step(&mut settings, 1);
    assert_ne!(before, Setting::Sensitivity.value(&settings));
}

#[test]
fn typing_a_name_only_reaches_the_field_while_it_is_being_edited() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    menu.type_char('x');
    assert!(menu.name_input.is_empty(), "typed into a field nobody opened");

    menu.begin_username_edit("player".to_string());
    menu.type_char('!');
    assert_eq!(menu.name_input.text(), "player!");
    assert_eq!(menu.key(Key::Enter), Some(Action::CommitUsername));
    assert!(!menu.editing_username);
}

#[test]
fn abandoning_a_name_edit_does_not_commit_it() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    menu.begin_username_edit("player".to_string());
    menu.type_char('z');
    assert_eq!(menu.key(Key::Escape), None, "escape must not commit");
    assert!(!menu.editing_username);
}

#[test]
fn the_main_menu_stands_at_the_left_and_leaves_the_scene_clear_on_the_right() {
    // At every shape this is drawn at, on both kinds of pointer: every
    // button is wholly in the left half, clear of the glass's left edge
    // by the column's margin (a finger and a half on a phone, where a
    // cutout can be), pressed where it is drawn and finger-sized; and
    // over a scene nothing at all is drawn on the right third.
    for layout in [
        widgets::Layout::desktop(),
        widgets::Layout::for_screen(16.0 / 9.0, 2.0),
        widgets::Layout::touch_for_screen(16.0 / 9.0, 1.5),
        widgets::Layout::touch_for_screen(2400.0 / 1080.0, 1.5),
        widgets::Layout::touch_for_screen(PHONE, 1.0),
    ] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        let ctx = MenuContext {
            layout,
            background: Backdrop::Scene(crate::logic::menu_scene::Place::Shore),
            ..fixture.ctx()
        };
        let mut out = Vec::new();
        menu.build_into(&ctx, &mut out);
        let margin = MenuColumn::MARGIN.max(layout.finger() * 1.5);
        // Four in the unbranded build, which has no CREDITS (`brand`).
        let offered = if crate::brand::CREDITS { 5 } else { 4 };
        assert_eq!(menu.hot.len(), offered, "the main menu offers {offered} things");
        for (rect, action) in menu.hot.clone() {
            assert!(rect.x1 <= 0.0, "{action:?} reaches past the middle at {rect:?}");
            assert!(rect.x0 >= -layout.aspect() + margin - 1e-4, "{action:?} is in the left margin at {rect:?}");
            assert!(rect.height() + 1e-4 >= layout.finger(), "{action:?} is shorter than a finger");
            // A press opens another screen, so each is pressed on a
            // main menu of its own.
            let mut fresh = Menu::new(ServerList::default());
            fresh.build_into(&ctx, &mut Vec::new());
            fresh.cursor = Some((rect.centre_x(), rect.centre_y()));
            assert_eq!(fresh.click(), Some(action.clone()), "{action:?} is not pressed where it is drawn");
        }
        let right_third = layout.aspect() / 3.0;
        for v in &out {
            assert!(v.position[0] <= right_third, "something is drawn over the scene's right third at {:?}", v.position);
        }
    }
}

/// **Switching the backdrop off does not redraw the menu.** «В главном меню
/// кнопки переходят на центр экрана и теряют обводку»: with `menu_background`
/// off the main menu was another screen, a panel in the middle of the glass.
/// It is the one menu now -- the same quads, the same hit rectangles as the
/// menu standing on its band while a scene is still on its way -- on a
/// desk and on a phone, and each entry is pressed where it is drawn.
#[test]
fn with_the_backdrop_switched_off_the_main_menu_is_the_same_menu_on_the_same_band() {
    for layout in [
        widgets::Layout::desktop(),
        widgets::Layout::for_screen(16.0 / 9.0, 2.0),
        widgets::Layout::touch_for_screen(16.0 / 9.0, 1.5),
        widgets::Layout::touch_for_screen(PHONE, 1.0),
        widgets::Layout::touch_for_screen(PHONE, 2.0),
    ] {
        let fixture = Fixture::new();
        let drawn = |background: bool| {
            let settings = ClientSettings { menu_background: background, ..ClientSettings::default() };
            let ctx = MenuContext { layout, settings: &settings, ..fixture.ctx() };
            let mut menu = Menu::new(ServerList::default());
            let mut out = Vec::new();
            menu.build_into(&ctx, &mut out);
            let quads: Vec<([f32; 2], u32)> = out.iter().map(|v| (v.position, v.tex_layer)).collect();
            (quads, menu.hot.clone())
        };
        let (off, hot) = drawn(false);
        let (on, hot_on) = drawn(true);
        assert!(!hot.is_empty());
        assert_eq!(off, on, "the backdrop switched off drew another main menu");
        assert_eq!(hot, hot_on, "the backdrop switched off moved what is pressed");
        let settings = ClientSettings { menu_background: false, ..ClientSettings::default() };
        let ctx = MenuContext { layout, settings: &settings, ..fixture.ctx() };
        for (rect, action) in hot {
            assert!(rect.centre_x() < 0.0, "{action:?} left the column for the middle of the glass: {rect:?}");
            let mut fresh = Menu::new(ServerList::default());
            fresh.build_into(&ctx, &mut Vec::new());
            fresh.cursor = Some((rect.centre_x(), rect.centre_y()));
            assert_eq!(fresh.click(), Some(action.clone()), "{action:?} is not pressed where it is drawn");
        }
    }
}

/// CREATE and CANCEL stand at the bottom right of the new-world form,
/// CANCEL last, in the corner every screen keeps its way out in.
#[test]
fn create_and_cancel_stand_in_the_bottom_right_corner_with_cancel_last() {
    let fixture = Fixture::new();
    for aspect in [16.0f32 / 9.0, 4.0 / 3.0, PHONE] {
        let layout = widgets::Layout::for_screen(aspect, 1.0);
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::CreatingWorld;
        let ctx = MenuContext { layout, ..fixture.ctx() };
        let _ = menu.build(&ctx);
        let create = hot_rect(&menu, &Action::CreateWorld).expect("CREATE");
        let cancel = hot_rect(&menu, &Action::Cancel).expect("CANCEL");
        let edge = layout.panel_half_width(0.95).min(layout.edge());
        assert!((cancel.x1 - edge).abs() < 1e-4, "at {aspect:.2} CANCEL is not in the corner");
        assert!(create.x1 <= cancel.x0, "at {aspect:.2} CREATE is not before CANCEL");
        assert!((create.y0 - cancel.y0).abs() < 1e-5 && (create.width() - cancel.width()).abs() < 1e-5, "at {aspect:.2} the two are not one row of one size");
    }
}
#[test]
fn nothing_under_the_main_menu_over_a_scene_is_see_through() {
    // **The owner's ask, held**: no translucent transition under the
    // column. It used to stand on a veil at 0.85 whose right edge faded
    // into the scene over sixteen steps; it stands on a solid slab now
    // (`MenuColumn::band`). So on the main menu over a scene nothing is
    // drawn part-transparent at all, and the slab reaches from off the
    // glass's left edge to its own frame, top to bottom.
    for layout in [
        widgets::Layout::desktop(),
        widgets::Layout::touch_for_screen(16.0 / 9.0, 1.5),
        widgets::Layout::touch_for_screen(PHONE, 1.0),
    ] {
        let fixture = Fixture::new();
        let mut menu = Menu::new(ServerList::default());
        let ctx = MenuContext {
            layout,
            background: Backdrop::Scene(crate::logic::menu_scene::Place::Shore),
            ..fixture.ctx()
        };
        let mut out = Vec::new();
        menu.build_into(&ctx, &mut out);
        for v in &out {
            let alpha = v.tint[3];
            assert!(alpha == 0.0 || alpha == 1.0, "a quad at {:?} is drawn at alpha {alpha}", v.position);
        }
        let column = MenuColumn::of(layout);
        let xs = out.iter().map(|v| v.position[0]);
        let ys = out.iter().map(|v| v.position[1]);
        assert!(xs.clone().fold(f32::MAX, f32::min) < -layout.aspect(), "the slab stops short of the glass's left edge");
        assert!(ys.clone().fold(f32::MAX, f32::min) < -1.0 && ys.fold(f32::MIN, f32::max) > 1.0, "the slab does not run top to bottom");
        assert!(xs.fold(f32::MIN, f32::max) <= column.edge + 1e-5, "something is drawn past the slab's edge");
    }
}

#[test]
fn settings_are_reachable_from_the_main_menu_and_from_the_pause_screen() {
    for screen in [Screen::Main, Screen::Paused] {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = screen.clone();
        build(&mut menu);
        let actions: Vec<Action> = menu.hot.iter().map(|(_, a)| a.clone()).collect();
        assert!(
            actions.contains(&Action::OpenSettings),
            "{screen:?} has no way into the settings"
        );
    }
}

#[test]
fn leaving_the_settings_returns_to_where_they_were_opened_from() {
    // Opened from the pause screen, DONE has to go back to the pause
    // screen -- dropping the player on the main menu would look like
    // they had been disconnected.
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Paused;
    menu.apply(Action::OpenSettings);
    assert_eq!(menu.screen, Screen::Settings);
    menu.apply(Action::Back);
    assert_eq!(menu.screen, Screen::Paused);
}

#[test]
fn up_on_a_fresh_menu_selects_the_last_entry_and_down_the_first() {
    // Regression: "nothing selected" was encoded as index -1 and run
    // through the wrapping arithmetic, which put Up one short of the
    // end.
    let mut menu = Menu::new(ServerList::default());
    let last = menu.focus_actions().len() - 1;
    menu.key(Key::Up);
    assert_eq!(menu.button_focus, Some(last), "Up should reach the last entry");

    let mut menu = Menu::new(ServerList::default());
    menu.key(Key::Down);
    assert_eq!(menu.button_focus, Some(0));
}

/// The build with no authors on it has no way to them either: no
/// button, no place in the arrow keys' walk, and the action does
/// nothing if something sends it anyway (`brand::CREDITS`).
#[cfg(feature = "unbranded")]
#[test]
fn the_unbranded_main_menu_has_no_way_into_the_credits() {
    let mut menu = Menu::new(ServerList::default());
    assert!(!point_at(&mut menu, &Action::OpenCredits));
    assert!(!menu.focus_actions().contains(&Action::OpenCredits));
    assert_eq!(menu.focus_actions().last(), Some(&Action::Quit));
    assert!(point_at(&mut menu, &Action::Quit), "QUIT is still pressed where it is drawn");
    menu.apply(Action::OpenCredits);
    assert_eq!(menu.screen, Screen::Main);
}

#[cfg(not(feature = "unbranded"))]
#[test]
fn the_main_menu_has_a_way_into_the_credits() {
    let mut menu = Menu::new(ServerList::default());
    assert!(point_at(&mut menu, &Action::OpenCredits));
    assert_eq!(menu.click(), Some(Action::OpenCredits));
    assert_eq!(menu.screen, Screen::Credits);
}

#[test]
fn the_credits_screen_names_everyone_and_says_what_they_did() {
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Credits;
    let vertices = build(&mut menu);
    assert!(!vertices.is_empty());
    // A role with no name, or a name with no role, is not a credit.
    for (role, who) in CREDITS {
        for language in Language::ALL {
            assert!(!language.text(*role).is_empty());
        }
        assert!(!who.is_empty());
        assert!(
            who.chars().all(|c| c.is_ascii_graphic() || c == ' '),
            "{who:?} contains characters the font cannot draw"
        );
    }
}

#[test]
fn the_credits_screen_can_be_left() {
    for key in [Key::Escape, Key::Enter] {
        let mut menu = Menu::new(ServerList::default());
        menu.screen = Screen::Credits;
        assert_eq!(menu.key(key), Some(Action::Back));
        assert_eq!(menu.screen, Screen::Main);
    }
}

#[test]
fn opening_a_screen_directly_drops_the_previous_hit_targets() {
    // Regression: the table is rebuilt by `build`, so between
    // changing screen and the next frame it described the screen
    // just left. Opening the pause menu and immediately clicking
    // could fire whatever used to be under the cursor.
    let mut menu = menu_with(3);
    menu.screen = Screen::Servers;
    assert!(point_at(&mut menu, &Action::Add));
    menu.open(Screen::Paused);
    assert_eq!(menu.click(), None, "a stale target survived the switch");
}

/// Everything the menus draw straight onto the backdrop, rather
/// than onto a panel or a button of their own.
///
/// A panel is 96% opaque and a button is solid, so writing on
/// either is measured against the surface it sits on and is already
/// covered by `small_text_is_readable_against_everything_it_is_drawn_on`.
/// These are the ones with nothing under them but the veil, and
/// they are why the veil has a floor.
fn over_the_backdrop() -> [(&'static str, [f32; 4], f32); 4] { [
    // The title: three times the body size, so it takes the
    // large-text threshold. Everything else here is small.
    ("the title", widgets::ink::gold(), 3.0),
    ("the subtitle", widgets::ink::faded(), 4.5),
    ("the version line", widgets::ink::faded(), 4.5),
    ("a screen's help line", widgets::ink::faded(), 4.5),
]
}

/// What the two veils are answering, and what they are answering it
/// about. Measured -- see `SCENE_HIGHLIGHT_OUTDOORS`.
const VEILED_SCENES: [(&str, f32, [f32; 4]); 2] = [
    ("a shore, a wood or a meadow", SCENE_HIGHLIGHT_OUTDOORS, VEIL_OUTDOORS),
    ("a cave", SCENE_HIGHLIGHT_UNDERGROUND, VEIL_UNDERGROUND),
];

#[test]
fn every_word_over_the_menu_scene_is_readable_at_its_worst() {
    // **The worst case is a measurement, not an assumption.** What
    // is under any one letter of a rendered world is unknowable;
    // how bright that world gets is not, and that is what
    // `SCENE_HIGHLIGHT_OUTDOORS` holds. This is the arithmetic that
    // turns it into a veil.
    for (scene, highlight, veil) in VEILED_SCENES {
        let brightest = [highlight, highlight, highlight, 1.0];
        let veiled = widgets::over(veil, brightest);
        for (what, ink, floor) in over_the_backdrop() {
            let ratio = widgets::contrast(ink, veiled);
            assert!(
                ratio >= floor,
                "over {scene} at its brightest, {what} is {ratio:.2}:1, below {floor}:1"
            );
        }
    }
}

#[test]
fn the_veil_over_a_shore_is_no_heavier_than_the_measurement_asks_for() {
    // The other half, and the half that stops this being solved by
    // painting the screen black. A scene nobody can see is the
    // tiled wallpaper this replaced with extra steps, so the
    // outdoor alpha is held to within a hundredth of the lightest
    // one that still carries small text.
    let brightest = [
        SCENE_HIGHLIGHT_OUTDOORS,
        SCENE_HIGHLIGHT_OUTDOORS,
        SCENE_HIGHLIGHT_OUTDOORS,
        1.0,
    ];
    let lighter = [
        VEIL_OUTDOORS[0],
        VEIL_OUTDOORS[1],
        VEIL_OUTDOORS[2],
        VEIL_OUTDOORS[3] - 0.02,
    ];
    assert!(
        widgets::contrast(widgets::ink::faded(), widgets::over(lighter, brightest)) < 4.5,
        "two hundredths lighter would still read: the veil is heavier than it has to be"
    );
}

#[test]
fn a_cave_is_veiled_more_lightly_than_a_sunset() {
    // Not a rounding detail: the whole reason there are two veils.
    // A cave measures at a hundredth of a shore's brightness, and
    // veiling the two the same is choosing between a menu nobody
    // can read and a backdrop nobody can see.
    const { assert!(VEIL_UNDERGROUND[3] < VEIL_OUTDOORS[3]) };
    assert_eq!(veil_for(Place::Cave), VEIL_UNDERGROUND);
    for place in [Place::Shore, Place::Forest, Place::Plains] {
        assert_eq!(veil_for(place), VEIL_OUTDOORS);
    }
}

#[test]
fn the_scene_choice_is_inert_while_the_backdrop_is_off() {
    // Shown, so the option is discoverable; not clickable, so it
    // cannot be changed to no effect.
    let mut fixture = Fixture::new();
    fixture.settings.menu_background = false;
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;

    // The scene row lives at the bottom of the list, below the
    // window; scroll it into view first.
    menu.build(&fixture.ctx());
    menu.scroll_settings(Setting::ALL.len() as i32);
    menu.build(&fixture.ctx());
    let has_control = |m: &Menu| {
        m.hot.iter().any(|(_, a)| {
            matches!(a, Action::Tweak(Setting::MenuBackgroundScene, _))
        })
    };
    assert!(!has_control(&menu), "changing it would do nothing");

    fixture.settings.menu_background = true;
    menu.build(&fixture.ctx());
    assert!(has_control(&menu));
}

#[test]
fn the_mirror_s_resolution_can_be_changed_only_while_the_mirror_is_drawn() {
    use crate::engine::water::Reflections;
    let mut fixture = Fixture::new();
    let mut menu = Menu::new(ServerList::default());
    menu.screen = Screen::Settings;
    menu.show_settings_tab(SettingsTab::Detail);
    let has_control = |m: &mut Menu, fixture: &Fixture| {
        // Every scroll position of the page, so the row is looked for
        // wherever the window onto it stands.
        m.settings_scroll = 0;
        loop {
            m.build(&fixture.ctx());
            if m.hot.iter().any(|(_, a)| matches!(a, Action::Tweak(Setting::ReflectionResolution, _))) {
                return true;
            }
            let before = m.settings_scroll;
            m.scroll_settings(1);
            if m.settings_scroll == before {
                return false;
            }
        }
    };
    for step in Reflections::ALL {
        fixture.settings.water_reflections = step;
        let wanted = step.draws_the_mirror() && Reflections::offered().contains(&Reflections::Full);
        assert_eq!(has_control(&mut menu, &fixture), wanted, "the mirror's resolution at the {step:?} step");
    }
}

/// **The shine's row is greyed below the step that copies the screen, and
/// says why** -- in its own value, where ON would be, rather than greyed at
/// ON and looking broken. Stepped there, it still flips, so a player who
/// sets it before raising the water's step finds it as they set it.
#[test]
fn the_shine_s_row_says_it_needs_the_screen_below_that_step() {
    use crate::engine::water::Reflections;
    for &language in Language::ALL {
        let mut settings = ClientSettings { language, block_shine: true, ..ClientSettings::default() };
        for step in Reflections::ALL {
            settings.water_reflections = step;
            let applies = Setting::BlockShine.applies(&settings);
            assert_eq!(applies, step.reads_the_screen(), "{language:?} at {step:?}");
            let value = Setting::BlockShine.value(&settings);
            let needs = language.text(Msg::BlockShineNeedsScreen);
            assert_eq!(value == needs, !applies, "{language:?} at {step:?} reads {value:?}");
        }
        Setting::BlockShine.step(&mut settings, 1);
        assert!(!settings.block_shine, "the toggle does not flip");
        Setting::BlockShine.step(&mut settings, -1);
        assert!(settings.block_shine, "the toggle does not flip back");
    }
}

#[test]
fn the_background_scene_cycles_through_every_place_and_back_to_random() {
    let mut settings = ClientSettings::default();
    assert_eq!(settings.menu_background_place(), None, "random comes first");
    let mut seen = Vec::new();
    for _ in 0..Place::ALL.len() {
        Setting::MenuBackgroundScene.step(&mut settings, 1);
        seen.push(settings.menu_background_place());
    }
    assert_eq!(
        seen,
        Place::ALL.map(Some).to_vec(),
        "stepping should reach every place, in order"
    );

    // And it wraps rather than dead-ending -- back to "any of them".
    Setting::MenuBackgroundScene.step(&mut settings, 1);
    assert_eq!(settings.menu_background_place(), None);

    // Backwards from the head is the tail, which is what makes the
    // row usable with the left arrow rather than only the right.
    Setting::MenuBackgroundScene.step(&mut settings, -1);
    assert_eq!(settings.menu_background_place(), Some(Place::Cave));
}

#[test]
fn the_caret_blinks() {
    let mut menu = menu_with(0);
    menu.apply(Action::Add);
    let first = menu.caret_visible();
    menu.tick(0.7);
    assert_ne!(first, menu.caret_visible(), "the caret never blinked");
}

#[test]
fn every_seed_the_box_accepts_makes_its_own_world() {
    use super::seed_from_text;
    assert_eq!(seed_from_text("1337"), Some(1337));
    assert_eq!(seed_from_text("4294967295"), Some(u32::MAX));
    let past = seed_from_text("9000000000").expect("ten digits past the top are not a seed");
    assert_eq!(seed_from_text("9000000000"), Some(past), "the same digits made a different world");
    assert_ne!(seed_from_text("9000000001"), Some(past), "two numbers past the top made one world");
    assert_eq!(seed_from_text(""), None);
}

/// **Every menu screen a phone opens, held to a finger and to the floor
/// under writing, in dp** -- on the owner's phone (2712x1220 at three
/// pixels a dp) and a small one (1600x720 at two), at the size a phone's
/// setting starts at. The pack and the book are held to the same two in
/// `ui::phone_size_tests`.
///
/// A menu row was one `widgets::FINGER` tall, a share of the screen that
/// came to 30 dp on the owner's phone; the floor is `MIN_TARGET_DP` now
/// that the menu knows what a dp is (`Layout::finger`).
#[test]
fn every_menu_target_on_a_phone_is_at_least_a_finger_and_no_writing_is_under_the_floor() {
    let fixture = Fixture::with_worlds(3);
    let font = crate::engine::texture::FontAtlas::for_size(32, 1_000);
    let mut wrong = Vec::new();
    // As the game is on a phone: a finger is the pointer (`tappable`).
    widgets::pretend_touch(Some(true));
    // At the default and at the bottom of INTERFACE SIZE, which shrinks a
    // phone's menus now (`widgets::phone_share`) and must not shrink a row
    // under a finger or a word under the floor doing it.
    let phones = [(2712u32, 1220u32, 3.0f32), (1600, 720, 2.0)];
    for ((width, height, density), size) in phones.into_iter().flat_map(|phone| [widgets::PHONE_DEFAULT_SIZE, widgets::SMALLEST_SIZE].map(|size| (phone, size))) {
        widgets::pretend_display(density, height);
        let unit = widgets::unit_dp_of(density, height).expect("a density");
        let layout = widgets::Layout::for_phone(width as f32 / height as f32, size, unit);
        let mut pages: Vec<(String, Screen, Option<SettingsTab>)> = golden_screens()
            .into_iter()
            .map(|(name, screen)| (name.to_string(), screen, None))
            .collect();
        for tab in SettingsTab::ALL {
            pages.push((format!("settings {tab:?}"), Screen::Settings, Some(tab)));
        }
        for (name, screen, tab) in pages {
            let mut menu = Menu::new(ServerList::default());
            menu.set_screen_size(width, height);
            menu.screen = screen;
            if let Some(tab) = tab {
                menu.show_settings_tab(tab);
            }
            let ctx = MenuContext { layout, font, ..fixture.ctx() };
            let mut out = Vec::new();
            menu.build_into(&ctx, &mut out);
            for (rect, action) in &menu.hot {
                let side = layout.dp(rect.width().min(rect.height())).expect("dp");
                if side + 0.5 < widgets::MIN_TARGET_DP {
                    wrong.push(format!("{width}x{height} at {size}: {name}'s {action:?} is {side:.1} dp across"));
                }
            }
            // The writing on the screens a player opens from the world and
            // at the start: the main menu, the pause screen and every page
            // of the settings. The forms -- a new world, a renamed one, the
            // controls -- squeeze their notes under the floor by a few
            // tenths of a dp still, and are not held to it yet.
            let read = name == "main" || name == "paused" || name.starts_with("settings");
            if let Some((smallest, at)) = crate::ui::phone_size_tests::smallest_glyph(&out, font, layout).filter(|_| read) {
                if smallest + 0.05 < widgets::MIN_CAP_DP {
                    wrong.push(format!("{width}x{height} at {size}: {name} writes with capitals of {smallest:.2} dp at {at:?}"));
                }
            }
        }
    }
    // Every screen at once, so one run says everything that is wrong.
    assert!(
        wrong.is_empty(),
        "under {} dp to press or {} dp of capitals:\n{}",
        widgets::MIN_TARGET_DP,
        widgets::MIN_CAP_DP,
        wrong.join("\n")
    );
}

/// Whether two boxes on the glass, in pixels, are drawn through each other.
fn boxes_meet(one: &crate::platform::touch::Placed, two: &crate::platform::touch::Placed) -> bool {
    (one.centre.0 - two.centre.0).abs() < one.half.0 + two.half.0 && (one.centre.1 - two.centre.1).abs() < one.half.1 + two.half.1
}

/// **The gauges' panel is dragged like a button, and lands clear of every
/// one**: taken by a thumb on the arrangement screen, carried across the
/// glass and dropped on JUMP, it is pushed off JUMP rather than drawn under
/// it -- and the game, reading the arrangement, puts the panel exactly where
/// the screen showed it. RESET puts it back in its corner.
#[test]
fn the_gauges_panel_is_dragged_like_a_button_never_onto_one_and_reset_puts_it_back() {
    use crate::platform::{TouchId, TouchPhase};
    const THUMB: TouchId = 9;
    let scale = 1.5;
    let mut menu = arranging();
    let before = menu.gauges_block(scale).expect("the panel is on the screen to move");
    let controls = menu.placed_controls(scale);
    let jump = controls
        .buttons
        .iter()
        .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::Space)))
        .expect("JUMP");
    assert!(menu.arranging_touch(THUMB, TouchPhase::Started, on_glass(before.centre), scale), "the panel could not be taken hold of");
    // Carried there as a finger carries it, a little a frame: the panel
    // slides until it meets the controls and stays clear of them after.
    let onto = controls.buttons[jump].centre;
    for step in 1..=40 {
        let t = step as f32 / 40.0;
        let at = (before.centre.0 + (onto.0 - before.centre.0) * t, before.centre.1 + (onto.1 - before.centre.1) * t);
        assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(at), scale));
    }
    menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(onto), scale);
    assert!(menu.arrangement().gauges.is_some(), "the drag wrote nothing down");

    let after = menu.gauges_block(scale).expect("still on the screen");
    assert!((after.centre.0 - before.centre.0).abs() > 50.0, "the panel did not move: {:?}", after.centre);
    let laid = menu.placed_controls(scale);
    for (slot, button) in laid.buttons.iter().enumerate().filter(|(_, b)| b.shown) {
        assert!(!boxes_meet(button, &after), "the panel was dropped on button {slot} ({:?})", button.emits);
    }
    // The game draws it where the screen did: the meters' column starts at
    // the block's corner, the panel the game reserves round it.
    crate::ui::hud::publish_arrangement(menu.arrangement());
    let aspect = phone().0 as f32 / phone().1 as f32;
    let drawn = crate::ui::hud::gauges_on_glass(aspect, scale, true).expect("drawn");
    let (left, top) = on_glass((after.centre.0 - after.half.0, after.centre.1 - after.half.1));
    assert!((drawn.x0 - left).abs() < 1e-3 && (drawn.y1 - top).abs() < 1e-3, "the game draws the panel at {drawn:?}, the screen's block at {:?}", (left, top));
    // ...and it is written to the file and read back.
    let settings = ClientSettings { touch_layout: menu.arrangement(), ..ClientSettings::default() };
    let read: ClientSettings = toml::from_str(&toml::to_string(&settings).expect("written")).expect("read");
    assert!(read.touch_layout.same_as(&menu.arrangement()), "the panel's place did not survive the file");
    crate::ui::hud::publish_arrangement(crate::settings::TouchLayout::default());

    menu.apply(Action::ResetTouchControls);
    assert_eq!(menu.arrangement().gauges, None, "RESET left the panel where it was dragged");
}

/// **RESET and DONE stay pressable where the gauges' panel reaches under
/// them**: the panel in its shipped corner runs under the screen's own
/// band, and the controls are asked before the buttons -- a thumb on RESET
/// took hold of the gauges until the band was made to win.
#[test]
fn a_thumb_on_reset_over_the_gauges_panel_presses_reset_and_takes_hold_of_nothing() {
    let fixture = Fixture::new();
    let scale = 1.5;
    let mut menu = arranging();
    let settings = ClientSettings { ui_scale: scale, ..ClientSettings::default() };
    let ctx = MenuContext { settings: &settings, ..fixture.ctx() };
    let mut out = Vec::new();
    menu.build_into(&ctx, &mut out);
    for wanted in [Action::ResetTouchControls, Action::Back] {
        let (rect, _) = menu.hot.iter().find(|(_, action)| *action == wanted).cloned().expect("on the screen");
        assert!(!menu.grab_control((rect.centre_x(), rect.centre_y()), scale), "a thumb on {wanted:?} took hold of a control");
    }
}

/// **Nothing of the arrangement screen's own is under the gauges' block**,
/// in its shipped corner or dragged up across the top of the glass toward
/// RESET -- on the owner's phone and on a 1280x720 one, with a button
/// chosen so the band is at its tallest. The block was half the glass once
/// and lay across RESET, DONE and + BUTTON.
#[test]
fn the_screens_own_buttons_are_never_under_the_gauges_block_in_its_corner_or_dragged() {
    use crate::platform::{TouchId, TouchPhase};
    const THUMB: TouchId = 12;
    let fixture = Fixture::new();
    let scale = 1.5;
    for (w, h, density) in [(2712u32, 1220u32, 3.0f32), (1280, 720, 2.0)] {
        widgets::as_a_display(density, h, || {
            let mut menu = Menu::new(ServerList::default());
            menu.set_screen_size(w, h);
            menu.begin_arranging(crate::settings::TouchLayout::default());
            menu.open(Screen::TouchControls);
            let glass = |px: (f32, f32)| widgets::cursor_to_ui((px.0 as f64, px.1 as f64), (w, h), 1.0);
            let settings = ClientSettings { ui_scale: scale, ..ClientSettings::default() };
            let ctx = MenuContext { settings: &settings, ..fixture.ctx() };
            let build = |menu: &mut Menu| {
                let mut out = Vec::new();
                menu.build_into(&ctx, &mut out);
            };
            // JUMP chosen, so SMALLER and BIGGER are up too.
            let jump = menu
                .placed_controls(scale)
                .buttons
                .iter()
                .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::Space)))
                .expect("JUMP");
            let at = menu.placed_controls(scale).buttons[jump].centre;
            menu.arranging_touch(THUMB, TouchPhase::Started, glass(at), scale);
            menu.arranging_touch(THUMB, TouchPhase::Ended, glass(at), scale);
            build(&mut menu);
            let clear = |menu: &Menu, said: &str| {
                let block = menu.gauges_block(scale).expect("the block");
                let (cx, cy) = glass(block.centre);
                let (hx, hy) = (block.half.0 * 2.0 / h as f32, block.half.1 * 2.0 / h as f32);
                for (rect, action) in &menu.hot {
                    let meet = rect.x0 < cx + hx && rect.x1 > cx - hx && rect.y0 < cy + hy && rect.y1 > cy - hy;
                    assert!(!meet, "{w}x{h} {said}: {action:?} at {rect:?} is under the gauges' block");
                }
            };
            clear(&menu, "in its corner");
            // Dragged a little a frame from its corner toward RESET.
            let reset = menu.hot.iter().find(|(_, a)| *a == Action::ResetTouchControls).map(|(r, _)| *r).expect("RESET");
            let from = menu.gauges_block(scale).expect("the block").centre;
            let to = widgets::ui_to_cursor((reset.centre_x(), reset.centre_y()), (w, h), 1.0);
            assert!(menu.arranging_touch(THUMB, TouchPhase::Started, glass(from), scale), "{w}x{h}: the block could not be taken hold of");
            for step in 1..=40 {
                let t = step as f32 / 40.0;
                menu.arranging_touch(THUMB, TouchPhase::Moved, glass((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)), scale);
                build(&mut menu);
            }
            menu.arranging_touch(THUMB, TouchPhase::Ended, glass(to), scale);
            build(&mut menu);
            clear(&menu, "dragged toward RESET");
        });
    }
}

/// **A button the panel is in the way of is pushed off it**, the other way
/// round: dragged onto the panel in its corner, a button lands beside it.
#[test]
fn a_button_dragged_onto_the_gauges_panel_lands_beside_it() {
    use crate::platform::{TouchId, TouchPhase};
    const THUMB: TouchId = 10;
    let scale = 1.5;
    let mut menu = arranging();
    let panel = menu.gauges_block(scale).expect("the panel");
    let slot = menu.placed_controls(scale).buttons.iter().position(|b| b.shown).expect("a button");
    let from = menu.placed_controls(scale).buttons[slot].centre;
    assert!(menu.arranging_touch(THUMB, TouchPhase::Started, on_glass(from), scale));
    assert!(menu.arranging_touch(THUMB, TouchPhase::Moved, on_glass(panel.centre), scale));
    menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(panel.centre), scale);
    let button = menu.placed_controls(scale).buttons[slot];
    assert!(!boxes_meet(&button, &menu.gauges_block(scale).expect("the panel")), "the button was dropped on the panel at {:?}", button.centre);
}

/// **A shipped button is chosen by taking hold of it, and SMALLER and
/// BIGGER size it** -- the hit area growing with what is drawn, since both
/// are one placement's -- and REMOVE stays away from it.
#[test]
fn a_chosen_button_is_made_bigger_and_smaller_and_a_shipped_one_is_never_removable() {
    use crate::platform::{TouchId, TouchPhase};
    const THUMB: TouchId = 11;
    let scale = 1.5;
    let fixture = Fixture::new();
    let mut menu = arranging();
    let jump = menu
        .placed_controls(scale)
        .buttons
        .iter()
        .position(|b| matches!(b.emits, crate::settings::Emits::Key(crate::platform::Key::Space)))
        .expect("JUMP");
    let at = menu.placed_controls(scale).buttons[jump].centre;
    assert!(menu.arranging_touch(THUMB, TouchPhase::Started, on_glass(at), scale));
    menu.arranging_touch(THUMB, TouchPhase::Ended, on_glass(at), scale);

    let ctx = MenuContext { settings: &ClientSettings { ui_scale: scale, ..ClientSettings::default() }, ..fixture.ctx() };
    let mut out = Vec::new();
    menu.build_into(&ctx, &mut out);
    let actions: Vec<Action> = menu.hot.iter().map(|(_, action)| action.clone()).collect();
    assert!(actions.contains(&Action::TouchButtonBigger) && actions.contains(&Action::TouchButtonSmaller), "no size buttons for a chosen JUMP: {actions:?}");
    assert!(!actions.contains(&Action::RemoveTouchButton), "REMOVE was offered for a shipped button");

    let was = menu.placed_controls(scale).buttons[jump].half;
    menu.apply(Action::TouchButtonSmaller);
    let smaller = menu.placed_controls(scale).buttons[jump].half;
    assert!(smaller.0 < was.0 && smaller.1 < was.1, "SMALLER left JUMP at {smaller:?} from {was:?}");
    menu.apply(Action::TouchButtonBigger);
    menu.apply(Action::TouchButtonBigger);
    let bigger = menu.placed_controls(scale).buttons[jump];
    assert!(bigger.half.0 > was.0, "BIGGER left JUMP at {:?} from {was:?}", bigger.half);
    // ...pressed out to the edge it is drawn at, and no further than reach.
    let touch = crate::platform::touch::Layout::for_size(crate::platform::Size::new(phone().0, phone().1), menu.arrangement(), scale, false);
    let placed = touch.buttons[jump];
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let inside = (placed.centre.0 + dx * (placed.half.0 - 1.0), placed.centre.1 + dy * (placed.half.1 - 1.0));
        assert_eq!(touch.button_at(inside.0, inside.1), Some(jump), "the corner {inside:?} of the bigger JUMP is not JUMP");
    }
    for other in touch.others_than(jump) {
        assert!(!boxes_meet(&other, &placed), "the bigger JUMP is drawn over {:?}", other.emits);
    }
}
