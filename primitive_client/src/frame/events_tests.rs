//! The glass as the frame routes it: the bar, the controls in the world,
//! and the pointer on a screen -- three owners of one finger, and the
//! seams between them, which is where touches went missing.

use super::*;
use crate::platform::touch::{Chord, Gesture, Hit, Pointer, Touch};
use crate::platform::{Size, TouchPhase};
use crate::settings::TouchLayout;
use crate::ui::hotbar::Gestures;

/// The phone this game is tested on, held sideways.
fn phone() -> Size {
    Size::new(2712, 1220)
}

/// INTERFACE SIZE as the phone is played at.
const SCALE: f32 = 1.5;

/// A moment `ms` milliseconds after an arbitrary start.
fn moment(ms: u64) -> Instant {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *START.get_or_init(Instant::now) + std::time::Duration::from_millis(ms)
}

/// Everything that can own a finger, held the way the frame holds it.
struct Glass {
    touch: Touch,
    bar: Gestures,
    pointer: Pointer,
}

impl Glass {
    fn new() -> Glass {
        let mut touch = Touch::default();
        touch.resize(phone(), TouchLayout::default(), SCALE);
        Glass {
            touch,
            bar: Gestures::default(),
            pointer: Pointer::default(),
        }
    }

    /// One touch while the world has the glass, offered to the bar first
    /// through the same function `touch_to_event` offers it through, and
    /// to the controls only if the bar did not take it.
    fn world(&mut self, id: u64, phase: TouchPhase, at: (f32, f32), ms: u64) -> Option<Hit> {
        let size = (phone().width, phone().height);
        if offer_to_the_bar(&mut self.bar, id, phase, at, size, SCALE, moment(ms)).is_some() {
            return None;
        }
        Some(self.touch.handle(id, phase, at.0, at.1, moment(ms)))
    }

    /// One touch while a screen has the glass.
    fn screen(&mut self, id: u64, phase: TouchPhase, at: (f32, f32), ms: u64) -> Gesture {
        self.pointer.handle(phone(), id, phase, at.0, at.1, moment(ms))
    }

    /// What the frame does once, after its touches, with who owns the glass.
    fn frame(&mut self, world_owns: bool) {
        settle_the_glass(world_owns, &mut self.touch, &mut self.pointer, &mut self.bar);
    }
}

/// The middle of the bar's middle slot, in pixels.
fn on_the_bar() -> (f32, f32) {
    let (w, h) = (phone().width as f32, phone().height as f32);
    // Searched for rather than worked out, so the fixture follows the bar
    // wherever its growth puts it -- and a little right of the middle,
    // because the middle of an even bar is the gap between two slots.
    let size = (phone().width, phone().height);
    (0..200)
        .flat_map(|step| (0..12).map(move |across| (w / 2.0 + across as f32 * 12.0, h - 2.0 - step as f32 * 2.0)))
        .find(|at| {
            offer_to_the_bar(&mut Gestures::default(), 99, TouchPhase::Started, *at, size, SCALE, moment(0))
                .is_some()
        })
        .expect("the bar is somewhere up the middle of the bottom edge")
}

/// A thumb that walked onto the bar and came up there stops walking.
///
/// **The bar used to claim a finger by where it was, not by where it
/// began.** Every move and every lift over the bar was swallowed whole --
/// so a walking thumb that drifted right onto the belt and lifted there
/// never told the stick it had gone, and the player walked on, in the
/// last direction the stick had heard, until a screen happened to open.
#[test]
fn a_thumb_that_walks_onto_the_bar_and_lifts_there_stops_walking() {
    let mut glass = Glass::new();
    let start = (phone().width as f32 * 0.2, phone().height as f32 * 0.8);
    glass.world(1, TouchPhase::Started, start, 0);
    glass.world(1, TouchPhase::Moved, (start.0 + 300.0, start.1), 20);
    assert!(glass.touch.stick() != (0.0, 0.0), "the stick did not walk at all");
    let bar = on_the_bar();
    glass.world(1, TouchPhase::Moved, bar, 40);
    glass.world(1, TouchPhase::Ended, bar, 60);
    assert_eq!(glass.touch.stick(), (0.0, 0.0), "the player walks on with no thumb on the glass");
}

/// A camera finger lifted over the bar does not eat the next tap.
///
/// The same swallowed lift, on the other thumb: the look area kept the
/// finger for ever, and since it takes one finger at a time every later
/// tap in it -- the one that opens a workbench, a chest, a door -- landed
/// on a look area that was already "busy" and did nothing at all.
#[test]
fn a_camera_finger_lifted_over_the_bar_does_not_eat_the_next_tap_on_a_workbench() {
    let mut glass = Glass::new();
    let look = (phone().width as f32 * 0.7, phone().height as f32 * 0.3);
    glass.world(2, TouchPhase::Started, look, 0);
    let bar = on_the_bar();
    glass.world(2, TouchPhase::Moved, bar, 30);
    glass.world(2, TouchPhase::Ended, bar, 60);
    let _ = glass.touch.take_place();

    // A plain tap on the workbench under the crosshair, by a finger the
    // phone numbers differently (the other thumb is on the glass).
    glass.world(3, TouchPhase::Started, look, 500);
    glass.world(3, TouchPhase::Ended, look, 580);
    assert!(glass.touch.take_place(), "the tap that opens the workbench did nothing");
}

/// A finger that started on the bar is still the bar's wherever it goes.
///
/// The other half of the rule, so the fix above does not undo it: a
/// thumb that lands on a slot and slides up off the belt is throwing,
/// and it must not also turn the camera or press what it ends on.
#[test]
fn a_finger_that_started_on_the_bar_is_the_bars_wherever_it_lifts() {
    let mut glass = Glass::new();
    let bar = on_the_bar();
    assert_eq!(glass.world(4, TouchPhase::Started, bar, 0), None);
    let above = (bar.0, bar.1 - 400.0);
    assert_eq!(glass.world(4, TouchPhase::Moved, above, 30), None, "the camera heard a finger the bar owns");
    assert_eq!(glass.world(4, TouchPhase::Ended, above, 60), None);
    assert_eq!(glass.touch.take_look_delta(), (0.0, 0.0));
}

/// A finger left on a screen that shut does not eat the first tap on the
/// next one.
///
/// **The pointer was never told the world had taken the glass back.** A
/// second finger's tap shuts the pack while the first is still resting
/// on the glass; that first finger then lifts in the world, where the
/// controls have never heard of it, and the pointer keeps it for ever.
/// The phone hands the next finger down the same number -- it always
/// gives the lowest one free -- so the next screen's first tap landed
/// "on top of" a finger that was already there and came to nothing.
#[test]
fn a_finger_left_on_a_closed_screen_does_not_eat_the_first_tap_on_the_next() {
    let mut glass = Glass::new();
    let rest = (300.0, 900.0);
    let close = (2400.0, 200.0);
    // The pack is open: one thumb rests, the other taps the way out.
    glass.screen(0, TouchPhase::Started, rest, 0);
    glass.screen(1, TouchPhase::Started, close, 100);
    assert!(matches!(glass.screen(1, TouchPhase::Ended, close, 160), Gesture::Tapped(_)));
    // The pack is shut. The resting thumb comes up in the world.
    glass.world(0, TouchPhase::Ended, rest, 300);
    glass.frame(true);

    // The pack again, and one plain tap on a slot.
    glass.frame(false);
    let slot = (1300.0, 600.0);
    glass.screen(0, TouchPhase::Started, slot, 1_000);
    assert_eq!(
        glass.screen(0, TouchPhase::Ended, slot, 1_080),
        Gesture::Tapped(Chord::Plain),
        "the first tap on the reopened pack did nothing",
    );
}

/// ...and a stale finger that had wandered does not swallow every tap.
///
/// The worse shape of the same leak: a pointer whose first finger had
/// travelled takes a newcomer for a palm (`Pointer` refuses a second
/// finger during a drag), so with a stale dragging finger in it *every*
/// tap on every screen was refused until a finger with the stale number
/// happened to come and go.
#[test]
fn a_wandered_finger_left_on_a_closed_screen_does_not_refuse_every_later_tap() {
    let mut glass = Glass::new();
    glass.screen(1, TouchPhase::Started, (300.0, 900.0), 0);
    glass.screen(1, TouchPhase::Moved, (300.0, 600.0), 40);
    // The screen goes -- the server shut the chest -- and the finger
    // comes up in the world.
    glass.world(1, TouchPhase::Ended, (300.0, 600.0), 200);
    glass.frame(true);
    glass.frame(false);
    for (n, id) in [0u64, 0, 2].into_iter().enumerate() {
        let at = (1300.0, 600.0);
        let t = 1_000 + n as u64 * 300;
        glass.screen(id, TouchPhase::Started, at, t);
        assert_eq!(
            glass.screen(id, TouchPhase::Ended, at, t + 80),
            Gesture::Tapped(Chord::Plain),
            "tap {n} on the next screen was refused",
        );
    }
}

/// **The map is let go of when the button is**, and until then the land
/// under the cursor stays under it.
///
/// Played through the release the frame plays (`on_mouse_release`),
/// because the journal's own `release` was always right: what was wrong
/// was that `on_mouse_button` returned on every button-up before it got
/// to the journal, so the drag a press began never ended, and a free
/// mouse with no button held went on sliding the map wherever it moved.
#[test]
fn a_released_button_lets_go_of_the_map() {
    use crate::ui::journal::{body_rect, Journal, Outcome, Tab};
    use crate::ui::map_screen::PlayerMark;
    let aspect = 16.0 / 9.0;
    let mark = PlayerMark { x: 40.0, z: -12.0, yaw: 0.3, known: true };
    let mut journal = Journal::new();
    journal.set_carries_map(true);
    assert!(journal.toggle(Tab::Map), "the map did not open");
    let mut menu = Menu::new(crate::ui::menu::ServerList::default());
    let body = body_rect(aspect);
    let ground = |journal: &Journal, at: (f32, f32)| journal.map_view().to_world(body, journal.placed(mark), at);

    let grabbed = (body.centre_x() - 0.2, body.centre_y() + 0.1);
    journal.set_cursor(Some(grabbed), aspect, mark);
    let under = ground(&journal, grabbed);
    assert_ne!(journal.press(aspect, mark), Outcome::Closed, "a press on the map shut the journal and took the mouse");

    // Dragged in a few steps, as the mouse reports it.
    let mut at = grabbed;
    for _ in 0..5 {
        at = (at.0 + 0.07, at.1 - 0.03);
        journal.set_cursor(Some(at), aspect, mark);
        let now = ground(&journal, at);
        assert!(
            (now.0 - under.0).abs() < 0.05 && (now.1 - under.1).abs() < 0.05,
            "the ground grabbed at {under:?} is not under the cursor any more: {now:?}",
        );
    }

    on_mouse_release(MouseButton::Left, &mut menu, &mut journal);
    let left = journal.map_view();
    for _ in 0..5 {
        at = (at.0 - 0.09, at.1 + 0.05);
        journal.set_cursor(Some(at), aspect, mark);
    }
    assert_eq!(journal.map_view(), left, "the map went on following a mouse with no button held");
}
