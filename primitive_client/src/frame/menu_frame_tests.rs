use super::*;
use crate::platform::touch::{Layout, Touch};
use crate::platform::{Size, TouchPhase};
use crate::settings::{Emits, TouchLayout};
use crate::ui::menu::{Screen, ServerList};

/// The phone this game is tested on, in its own pixels.
fn phone() -> Size {
    Size::new(2712, 1220)
}

/// INTERFACE SIZE, at a setting that is neither the default nor an
/// extreme -- the bar the controls are lifted clear of grows with
/// it, so a layout checked at 1.0 is not checked at all.
const SCALE: f32 = 1.5;

/// Everything the frame loop holds about the controls, held the way
/// the frame loop holds it: the settings, the menu, the controls the
/// game hit-tests, and the copy of the arrangement the frame passes
/// to them.
struct Frame {
    settings: ClientSettings,
    menu: Menu,
    touch: Touch,
    touch_layout: TouchLayout,
    unsaved: bool,
}

impl Frame {
    fn new() -> Frame {
        let settings = ClientSettings::default();
        let touch_layout = settings.touch_layout;
        let mut frame = Frame {
            settings,
            menu: Menu::new(ServerList::default()),
            touch: Touch::default(),
            touch_layout,
            unsaved: false,
        };
        // What the world does every frame it has fingers on it.
        frame.touch.resize(phone(), frame.touch_layout, SCALE);
        frame
    }

    /// One frame of the phase, decided exactly as `run` decides it.
    fn frame(&mut self, in_a_world: bool, paused: bool) {
        arrangement(
            menu_is_up(in_a_world, paused),
            phone(),
            SCALE,
            &mut self.settings,
            &mut self.menu,
            &mut self.touch,
            &mut self.touch_layout,
            &mut self.unsaved,
        );
        // ...and what the world does with the arrangement it is
        // handed, which is the other half of "did it reach the
        // game": see the `touch_controls` block in `run`.
        self.touch.resize(phone(), self.touch_layout, SCALE);
    }
}

/// Where the game draws a control, from an arrangement.
fn in_play(arrangement: TouchLayout, slot: usize) -> (f32, f32) {
    Layout::for_size(phone(), arrangement, SCALE, false).buttons[slot].centre
}

fn jump(arrangement: TouchLayout) -> usize {
    Layout::for_size(phone(), arrangement, SCALE, false)
        .buttons
        .iter()
        .position(|button| matches!(button.emits, Emits::Key(crate::platform::Key::Space)))
        .expect("the jump button is on the glass")
}

/// A point on the glass in the interface space the frame hands the
/// menu -- the same conversion `frame::events` does for a finger.
fn on_glass(px: (f32, f32)) -> (f32, f32) {
    crate::ui::widgets::cursor_to_ui(
        (px.0 as f64, px.1 as f64),
        (phone().width, phone().height),
        1.0,
    )
}

/// A button moved on the arrangement screen is moved in the world,
/// with the world merely paused behind it.
///
/// **The player's whole report.** The editor is reached from a world
/// through the pause menu and from nowhere else, and the phase that
/// carries what it holds into the settings and into the controls the
/// game hit-tests was called only while there was no world at all.
/// Everything done on that screen was dropped on the way out of it.
#[test]
fn a_button_moved_over_a_paused_world_is_moved_in_the_world() {
    let mut frame = Frame::new();
    let slot = jump(frame.settings.touch_layout);
    let was = in_play(frame.settings.touch_layout, slot);

    frame.menu.open(Screen::TouchControls);
    // The frame that opens the screen is the one that tells the
    // editor how big the glass is.
    frame.frame(true, true);

    // A thumb takes the button and carries it into the middle left
    // of the glass.
    let to = (phone().width as f32 * 0.35, phone().height as f32 * 0.42);
    assert!(
        frame
            .menu
            .arranging_touch(1, TouchPhase::Started, on_glass(was), SCALE),
        "a thumb in the middle of JUMP picked nothing up -- the editor \
was never told the size of the glass it is arranging",
    );
    frame
        .menu
        .arranging_touch(1, TouchPhase::Moved, on_glass(to), SCALE);
    frame
        .menu
        .arranging_touch(1, TouchPhase::Ended, on_glass(to), SCALE);
    frame.frame(true, true);

    // Where the game will draw it, and where a thumb will press it.
    let landed = in_play(frame.settings.touch_layout, slot);
    assert!(
        (landed.0 - to.0).abs() < 2.0 && (landed.1 - to.1).abs() < 2.0,
        "dropped at {to:?} and the world has it at {landed:?}",
    );
    assert_eq!(
        frame.touch.layout().buttons[slot].centre,
        landed,
        "the controls the game hit-tests were not rebuilt from the \
arrangement the player made",
    );
    assert_eq!(
        frame.touch.layout().button_at(landed.0, landed.1),
        Some(slot),
        "a thumb where the button is drawn pressed something else",
    );
    assert!(frame.unsaved, "nothing asked for the file to be written");
}

/// ...and it is still moved after the game is shut and opened again.
///
/// Through the text the settings file really holds, because what
/// would break here breaks in `serde` rather than in the struct.
#[test]
fn an_arrangement_made_over_a_paused_world_survives_the_settings_file() {
    let mut frame = Frame::new();
    let slot = jump(frame.settings.touch_layout);
    let was = in_play(frame.settings.touch_layout, slot);
    frame.menu.open(Screen::TouchControls);
    frame.frame(true, true);

    let to = (phone().width as f32 * 0.30, phone().height as f32 * 0.55);
    assert!(frame
        .menu
        .arranging_touch(2, TouchPhase::Started, on_glass(was), SCALE));
    frame
        .menu
        .arranging_touch(2, TouchPhase::Moved, on_glass(to), SCALE);
    frame
        .menu
        .arranging_touch(2, TouchPhase::Ended, on_glass(to), SCALE);
    frame.frame(true, true);

    let written = toml::to_string(&frame.settings).expect("the settings serialise");
    let read: ClientSettings = toml::from_str(&written).expect("and parse back");
    assert_eq!(
        in_play(read.touch_layout, slot),
        in_play(frame.settings.touch_layout, slot),
        "the arrangement did not survive the file",
    );
}

/// Leaving the screen hands the editor back what the player has,
/// rather than what the game shipped.
///
/// The editor holds a copy so that a drag can be abandoned; the copy
/// has to be refreshed from the settings every frame the screen is
/// shut, or the next opening starts from the shipped arrangement and
/// the player's own is quietly replaced by it the moment they touch
/// anything.
#[test]
fn opening_the_editor_again_starts_from_what_the_player_has() {
    let mut frame = Frame::new();
    let slot = jump(frame.settings.touch_layout);
    let was = in_play(frame.settings.touch_layout, slot);
    frame.menu.open(Screen::TouchControls);
    frame.frame(true, true);
    let to = (phone().width as f32 * 0.45, phone().height as f32 * 0.30);
    assert!(frame
        .menu
        .arranging_touch(3, TouchPhase::Started, on_glass(was), SCALE));
    frame
        .menu
        .arranging_touch(3, TouchPhase::Moved, on_glass(to), SCALE);
    frame
        .menu
        .arranging_touch(3, TouchPhase::Ended, on_glass(to), SCALE);
    frame.frame(true, true);
    let moved = frame.settings.touch_layout;

    // DONE, and then a few frames of the pause menu standing there.
    frame.menu.open(Screen::Settings);
    for _ in 0..3 {
        frame.frame(true, true);
    }
    assert!(
        frame.menu.arrangement().same_as(&moved),
        "the editor went back to the arrangement the game ships with",
    );
    assert!(
        frame.settings.touch_layout.same_as(&moved),
        "the settings lost the arrangement when the screen was left",
    );
    assert!(
        !frame.unsaved,
        "the file was not written on the way out of the screen",
    );
}

/// While the player is playing, the phase does nothing at all.
///
/// It is called every frame now rather than from one branch of the
/// loop, so "every frame" has to be free: no copying, no rebuilding
/// of the controls under a thumb that is using them, and above all
/// no writing of the settings file mid-stride.
#[test]
fn nothing_happens_to_the_controls_while_the_player_is_playing() {
    let mut frame = Frame::new();
    let slot = jump(frame.settings.touch_layout);
    let was = in_play(frame.settings.touch_layout, slot);
    frame.menu.open(Screen::TouchControls);
    frame.frame(true, true);
    assert!(frame
        .menu
        .arranging_touch(4, TouchPhase::Started, on_glass(was), SCALE));
    let to = (phone().width as f32 * 0.5, phone().height as f32 * 0.5);
    frame
        .menu
        .arranging_touch(4, TouchPhase::Moved, on_glass(to), SCALE);
    frame
        .menu
        .arranging_touch(4, TouchPhase::Ended, on_glass(to), SCALE);

    // ...and the player resumes before the phase has run: what the
    // editor holds stays in the editor.
    let before = frame.settings.touch_layout;
    for _ in 0..3 {
        frame.frame(true, false);
    }
    assert!(
        frame.settings.touch_layout.same_as(&before),
        "the editor reached into the settings of a game being played",
    );
    assert!(!frame.unsaved, "a file was asked for mid-stride");
}

/// The rule itself: a menu over a world is a menu.
#[test]
fn the_pause_menu_counts_as_a_menu_and_a_world_being_played_does_not() {
    assert!(menu_is_up(false, false), "the main menu");
    assert!(menu_is_up(true, true), "the pause menu over a world");
    assert!(!menu_is_up(true, false), "a world being played");
}
