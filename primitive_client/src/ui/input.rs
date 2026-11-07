//! What the player is holding down, and what that means in this game.
//!
//! Which keys are held and which went down this frame -- the press edge a
//! jump fires on -- is Bad Engine's (`bad_engine_ui::input::Keys`). What
//! is here is what the keys and the pointer *mean* to this game: the
//! square of the belt a number picks, the button held to mine, the thumb
//! on the stick, the rein and the shield.

use crate::platform::Key as KeyCode;

use bad_engine_ui::input::Keys;

use crate::logic::inventory::HOTBAR_SLOTS;

#[derive(Default)]
pub struct InputState {
    /// The keys held, and the ones that went down this frame.
    keys: Keys,
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub mouse_grabbed: bool,
    /// Which hotbar slot is selected. What is *in* that slot is the
    /// inventory's business -- it changes as the player mines, and input
    /// has no opinion about it.
    pub hotbar_slot: usize,
    /// Break is held down rather than clicked: mining takes time, so the
    /// frame loop needs to know the button is *still* down, not that it
    /// went down once.
    pub breaking: bool,
    /// The use button, held. **Tracked as a state and not only as a press**
    /// because the rod is wound back for as long as it is down: see
    /// `logic::fishing::Hold`.
    pub using: bool,
    /// A thumb on the act button as the careful dig, at something it digs up
    /// (`platform::touch::Touch::is_uprooting`): the sprint key and the
    /// left button, held, as one finger. Always false on a desktop, where the
    /// keys themselves are read.
    pub uprooting: bool,
    /// **A thumb on the act button as WORK**, at something worked by holding
    /// -- a pestle, a dasher (`platform::touch::Touch::is_working`). The use
    /// button held, on glass, where a press is only ever a tap and `using`
    /// is never set (`frame::events::use_button`). Always false on a
    /// desktop, where the button itself is read.
    pub working: bool,
    /// The rein key is down because a thumb is on the act button as the
    /// rein or the bags (`frame::events::act_on_the_glass`), and is let up
    /// when the thumb is (`frame::events::thumb_off_the_rein`). Never set on
    /// a desktop, where the key itself is read.
    pub rein_thumb: bool,
    /// **A whistle from the glass this frame**: the chat button held past
    /// `touch::WHISTLE_HOLD` (`Touch::take_whistle`). An edge, cleared at
    /// the frame's end, read beside the whistle key.
    pub whistle_thumb: bool,
    /// **The use button is a tap on glass**: a press with no release ever
    /// coming (`touch::Touch::take_place`), so `using` is never set and the
    /// press is `use_tapped` instead. Set by the use button's own event
    /// (`frame::events::use_button`), from the touch controls' setting.
    pub glass: bool,
    /// A tap of the use button on glass this frame: an edge, cleared at the
    /// frame's end. See `glass`.
    pub use_tapped: bool,
    /// Where a thumb is pushing, if there is a thumb.
    ///
    /// `(right, forward)`, each in -1..=1, and `None` on anything with
    /// a keyboard. Beside the keys rather than instead of them because
    /// the two are not the same kind of thing: four keys have one
    /// speed, and a thumb has every speed. Squashing the stick back
    /// into the keys would take away the only way to walk quietly up to
    /// a deer instead of charging at it.
    ///
    /// See `wish_direction`, which prefers this when it is there.
    pub stick: Option<(f32, f32)>,
    /// A key put down by a gesture that has no release coming -- a flick
    /// of a square off the bar, which is the drop key (`hotbar_gesture_event`)
    /// -- and let up again at the frame's end. **The drop key is read as a
    /// level now** (`logic::arms::Arms::step`: held, it charges a throw),
    /// and a press nobody ever let go of was a throw charged for ever.
    pub let_up: Option<KeyCode>,
}

impl InputState {
    pub fn set_key(&mut self, code: KeyCode, is_pressed: bool) {
        if is_pressed {
            if let Some(slot) = hotbar_slot_for(code) {
                if slot < HOTBAR_SLOTS {
                    self.hotbar_slot = slot;
                }
            }
        }
        self.keys.set(code, is_pressed);
    }

    pub fn is_down(&self, code: KeyCode) -> bool {
        self.keys.is_down(code)
    }

    /// Whether the key bound to an action is held.
    ///
    /// Everything that used to name a `KeyCode` inline goes through
    /// here, so a rebound key takes effect everywhere at once -- and so
    /// a player on a non-QWERTY layout is not walking forward with the
    /// key labelled Z.
    pub fn action_down(&self, binds: &crate::ui::keybinds::Keybinds, action: crate::ui::keybinds::Action) -> bool {
        self.keys.action_down(binds, action)
    }

    /// Whether the key bound to an action went down this frame.
    ///
    /// The press edge, not the held state: a jump has to fire once per
    /// press, or holding the key auto-hops.
    pub fn action_pressed(
        &self,
        binds: &crate::ui::keybinds::Keybinds,
        action: crate::ui::keybinds::Action,
    ) -> bool {
        self.keys.action_pressed(binds, action)
    }

    /// Moves the selection across the hotbar.
    ///
    /// Wraps over every slot *of the bar*, including empty ones.
    /// Skipping the empties would make the wheel land somewhere
    /// different depending on what the player happens to be carrying,
    /// and the number keys -- which cannot skip -- would then disagree
    /// with it.
    ///
    /// It used to wrap over every slot of the whole *inventory*, which
    /// is four times as many as the bar draws. Scrolling past the tenth
    /// selected a storage slot: the highlight vanished off the bar, and
    /// the server -- which clamps the selection to the bar -- then spent
    /// a different block from the one the client was checking.
    pub fn cycle_hotbar(&mut self, forward: bool) {
        let len = HOTBAR_SLOTS;
        self.hotbar_slot = if forward {
            (self.hotbar_slot + 1) % len
        } else {
            (self.hotbar_slot + len - 1) % len
        };
    }

    /// How hard the thumb is pushing, as a multiplier on walking speed.
    ///
    /// 1.0 on anything with a keyboard, because four keys have one
    /// speed and always did. On glass it is how far the stick is from
    /// its centre, which is what makes creeping up on an animal
    /// possible with a thumb.
    ///
    /// Never zero when the stick is held at all: `touch::Touch::stick`
    /// has already applied its dead zone and reports `(0, 0)` for a
    /// thumb that is merely resting, and a direction of zero stops the
    /// player without needing the speed to say so too.
    pub fn stick_speed(&self) -> f32 {
        match self.stick {
            Some((x, y)) => (x * x + y * y).sqrt().clamp(0.0, 1.0),
            None => 1.0,
        }
    }

    /// Whether the thumb is pushed far enough to mean "run".
    ///
    /// There is no sprint key to hold on a phone, and adding a fifth
    /// button for it would cost another piece of the world. Pushing the
    /// stick to its rim is what every game with a stick already means
    /// by running, so it is what this means too.
    pub fn stick_sprinting(&self) -> bool {
        // Not 1.0: a thumb cannot reliably reach the exact rim, and a
        // sprint that only works when it does is a sprint that feels
        // broken.
        const RIM: f32 = 0.85;
        self.stick.is_some() && self.stick_speed() >= RIM
    }

    pub fn accumulate_mouse(&mut self, dx: f32, dy: f32) {
        self.mouse_dx += dx;
        self.mouse_dy += dy;
    }

    /// Forgets every held key.
    ///
    /// Called when the cursor is released -- opening the pause menu, or
    /// alt-tabbing away. Key-up events don't arrive while the window
    /// isn't focused, so without this the player comes back still
    /// walking forward into whatever they were walking into.
    pub fn release_all(&mut self) {
        self.keys.release_all();
        self.mouse_dx = 0.0;
        self.mouse_dy = 0.0;
        // A thumb that was on the glass when the window went does not
        // send a touch-up either.
        self.stick = None;
        // Mouse-up does not arrive while the window is unfocused either,
        // so a player who alt-tabs mid-swing would come back still
        // mining whatever they were pointed at.
        self.breaking = false;
        self.rein_thumb = false;
    }

    /// Call once per frame after consuming mouse_dx/dy and the jump flag.
    pub fn end_frame(&mut self) {
        self.mouse_dx = 0.0;
        self.mouse_dy = 0.0;
        self.keys.end_frame();
        self.use_tapped = false;
        self.whistle_thumb = false;
        if let Some(key) = self.let_up.take() {
            self.keys.release(key);
        }
    }
}

/// The hotbar slot a number key names, if it names one.
///
/// Public because the inventory screen uses the same mapping for
/// "send what I am pointing at to slot 3", and two tables would be two
/// tables to keep in step.
pub fn hotbar_slot_for(code: KeyCode) -> Option<usize> {
    // The number row, in the order it sits on the keyboard: `0` is the
    // tenth square.
    bad_engine_ui::input::number_row(code)
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
