//! The screen you get for dying: the world goes black, and comes back
//! white.
//!
//! ## Why a cut and not a plate
//!
//! **It was a plate**: a red wash, a bevelled panel dropping in over it,
//! YOU DIED, the cause, RESPAWN and LEAVE THE WORLD as buttons, and a key
//! legend under them. Every piece of it had a reason (the history is in
//! this file's log), and together they were a menu -- a screen to read
//! and choose from at the one moment the player had chosen nothing.
//! The owner asked for the opposite: "просто резкое потемнение экрана с
//! белым текстом нажмите любую кнопку чтобы продолжить, и такое же
//! резкое осветление с возрождением". A cut to black says what happened
//! before a word is read, which is what the red was for; the one line of
//! white text says the only thing left to do.
//!
//! * **Any key, any click, any tap.** There is one thing to do, so every
//!   input is it -- except Escape, which still opens the pause menu, now
//!   the only way out of the world from here (the LEAVE button is gone).
//! * **Armed after a beat** ([`ARM_SECONDS`]). The press that was going
//!   on when the blow landed -- a swing, a held W, a tap on the attack
//!   button -- must not be read as "continue" on the very frame the
//!   screen appears, or a player killed mid-fight is respawned before
//!   they ever see that they died.
//! * **The cause is gone from the screen.** The server says it in chat,
//!   and [`DeathScreen::cause`] still holds it for anything that asks.
//! * **The way back is a flash** ([`FLASH_SECONDS`]): white the frame the
//!   server says the player stands again, fading off the world. The same
//!   hardness as the cut in, the other colour.
//!
//! ## Where the state lives
//!
//! Here, including the cause of death. It used to be an
//! `Option<String>` in `main`, read by six different pieces of the frame
//! loop to decide whether the player was dead -- so "is the death screen
//! up" and "is the player dead" were the same variable by coincidence
//! rather than by construction. Now there is one thing to ask.

use crate::engine::texture::FontAtlas;
use crate::ui::hotbar::HotbarVertex;
use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Painter};

/// How long the cut to black takes. A tenth of a second: hard enough to
/// read as a cut, long enough that it is not a single dropped frame.
const CUT_SECONDS: f32 = 0.10;
/// How long the screen ignores input after it opens. See the module note.
pub const ARM_SECONDS: f32 = 0.45;
/// When the line of text appears: after the black has landed, so the cut
/// reads first and the instruction second.
const TEXT_DELAY: f32 = 0.20;
/// How long the white of coming back takes to clear off the world.
pub const FLASH_SECONDS: f32 = 0.55;

/// How much of the screen the line of text takes, about the middle it is
/// centred on: what the frame loop asks before growing it -- see
/// `widgets::Layout::fit`. The black itself is the whole glass at any
/// size.
pub const EXTENT: (f32, f32) = (0.95, 0.08);

/// How much bigger than authored the line is drawn: the size every other
/// centred screen is, stopped by the glass if it has to be.
pub fn grow_by(layout: widgets::Layout) -> f32 {
    layout.no_more_than(widgets::screen_growth(layout), EXTENT)
}

/// The size the line is written at, in the font's own units.
const TEXT_SCALE: f32 = 1.0;

/// The death screen, and the fact of being dead.
#[derive(Default)]
pub struct DeathScreen {
    /// What killed the player. `None` means they are alive, and is the
    /// whole of what "alive" means to the rest of the client.
    cause: Option<String>,
    /// Seconds since it opened, which drives the cut and the arming.
    age: f32,
    /// Seconds since the player came back, while the white is clearing.
    revived: Option<f32>,
}

impl DeathScreen {
    pub fn new() -> Self {
        Self::default()
    }

    /// The player died. `cause` is the server's words for it -- the
    /// client cannot tell a fall from a fight.
    pub fn open(&mut self, cause: String) {
        self.cause = Some(cause);
        self.age = 0.0;
        self.revived = None;
    }

    /// They are back in the world: the black lifts as a flash of white.
    pub fn close(&mut self) {
        let was_dead = self.cause.take().is_some();
        self.age = 0.0;
        if was_dead {
            self.revived = Some(0.0);
        }
    }

    /// Forgets all of it, with no flash: a session is ending or a new one
    /// is starting. A world opened after a death in the last one must not
    /// arrive with the respawn's white over it.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_open(&self) -> bool {
        self.cause.is_some()
    }

    /// What killed them, for anything that wants to say so.
    ///
    /// Nothing outside the tests asks: the server has already said it in
    /// chat. But "what killed this player" is the one piece of state here
    /// that is about the world rather than about the drawing.
    #[allow(dead_code)]
    pub fn cause(&self) -> Option<&str> {
        self.cause.as_deref()
    }

    /// Whether a press now means "continue". See [`ARM_SECONDS`].
    pub fn takes_input(&self) -> bool {
        self.is_open() && self.age >= ARM_SECONDS
    }

    pub fn tick(&mut self, dt: f32) {
        // Clamped, so a long stall on the frame the player died (a chunk
        // landing, a mesh going up) does not skip the arming beat.
        let dt = dt.clamp(0.0, 0.1);
        if self.is_open() {
            self.age += dt;
        }
        if let Some(t) = self.revived.as_mut() {
            *t += dt;
            if *t >= FLASH_SECONDS {
                self.revived = None;
            }
        }
    }

    /// Eased 0..1 for a stage of the opening.
    fn phase(&self, delay: f32, length: f32) -> f32 {
        let t = ((self.age - delay) / length).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Whether anything here is still moving on time alone.
    ///
    /// While it is, the screen redraws differently every frame with no
    /// event behind it, so the caller has to keep rebuilding on time; once
    /// it settles a key comparison is enough. The margin covers the text
    /// reaching exactly full -- ending the rebuilds a frame early would
    /// freeze it at almost-opaque.
    pub fn is_animating(&self) -> bool {
        const SETTLED: f32 = TEXT_DELAY + CUT_SECONDS + 0.25;
        (self.is_open() && self.age < SETTLED) || self.revived.is_some()
    }

    /// A fingerprint of what `build` would draw, cheap enough to take
    /// every frame. The clocks are deliberately absent -- they move every
    /// frame, and `is_animating` is what covers them.
    pub fn ui_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.cause.hash(&mut h);
        self.revived.is_some().hash(&mut h);
        h.finish()
    }

    /// The `Vec`-returning form, kept for the tests.
    #[cfg(test)]
    pub fn build(&self, font: FontAtlas, language: Language) -> Vec<HotbarVertex> {
        let mut out = Vec::new();
        self.build_into(font, language, &mut out);
        out
    }

    /// The screen, appended to a list the caller keeps between frames.
    pub fn build_into(&self, font: FontAtlas, language: Language, out: &mut Vec<HotbarVertex>) {
        crate::ui::style::set_scope("death");
        if !self.is_open() {
            return;
        }
        let mut p = Painter::onto(font, std::mem::take(out));
        // **Opaque, not a wash.** The red wash left the world moving
        // behind the plate; the point of a cut is that it is gone.
        let cut = self.phase(0.0, CUT_SECONDS);
        p.scrim([0.0, 0.0, 0.0, cut]);
        let told = self.phase(TEXT_DELAY, CUT_SECONDS);
        if told > 0.0 {
            let line = language.text(crate::ui::lang::by_input(Msg::DeathHelp, Msg::DeathHelpTouch));
            let text = widgets::fit(line, TEXT_SCALE, EXTENT.0 * 2.0);
            p.text_centred(&text, 0.0, 0.0, TEXT_SCALE, [1.0, 1.0, 1.0, told]);
        }
        *out = p.into_vertices();
    }

    /// The white of coming back, over everything else in the interface.
    ///
    /// Its own call rather than part of [`DeathScreen::build_into`],
    /// because it is drawn when the player is *alive* -- every screen
    /// under it (the HUD, a loading bar) is already back -- and the frame
    /// loop draws the death screen only while they are dead.
    pub fn flash_into(&self, font: FontAtlas, out: &mut Vec<HotbarVertex>) {
        let Some(t) = self.revived else { return };
        let left = 1.0 - (t / FLASH_SECONDS).clamp(0.0, 1.0);
        // Squared: full white for the first frames, then off the world
        // quickly -- the hard edge of the cut, in the other direction.
        let alpha = left * left;
        if alpha <= 0.0 {
            return;
        }
        let mut p = Painter::onto(font, std::mem::take(out));
        p.scrim([1.0, 1.0, 1.0, alpha]);
        *out = p.into_vertices();
    }
}

#[cfg(test)]
#[path = "death_tests.rs"]
mod tests;
