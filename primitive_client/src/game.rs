//! **The client's short way in**: put a line on the screen, play a sound,
//! ask where the player is and what they are looking at.
//!
//! ```ignore
//! game::hud::notice("Темнеет");
//! game::sound::play("click");
//! ```
//!
//! ## Presentation, and nothing else
//!
//! **The client is never the authority** (see `CLAUDE.md`). It predicts,
//! the server decides, and anything that changes what is *true* -- a block,
//! a pack, a health bar -- belongs in `primitive_server::my_rules`, written
//! with `primitive_server::game`. So there is nothing in this file that
//! could change the world, by construction rather than by politeness: it
//! can show, it can sound, and it can read what the frame already knows.
//! A pebble shown here and not given there is a pebble that vanishes the
//! next time the server sends the pack.
//!
//! ## Why a mailbox and not a handle
//!
//! The frame's state is a hundred locals of `run` that `drain_network`
//! takes one by one, on purpose (see its note). Threading a handle to them
//! into every place a beginner might want to say something would be the
//! "forty-argument call" again. So the writing half is free functions that
//! post to a mailbox, and the frame empties it once, in [`frame`], into the
//! very banner, chat and sound a server's notice goes to.
//!
//! **Thread-local**, because the frame is one thread and so is each
//! scenario -- and scenarios run side by side in one process, where a
//! shared mailbox would show one test's notice on another's screen. Called
//! from any other thread, a request is posted to a mailbox nobody empties;
//! nothing a beginner writes runs anywhere but the frame.
//!
//! The reading half is a [`View`] handed to `my_client::every_frame`, built
//! from borrows: looking at something is a raycast, and a view computes it
//! only when asked rather than every frame for nobody.

// **A vocabulary, most of which the game as it ships never says.** The
// owner's hook (`my_client::every_frame`) ships empty, so every call here
// but the frame's own is unused in a build with nothing written into it --
// and a warning for each word nobody has said yet would be clippy refusing
// the game unchanged. Every call is exercised by the tests below and by
// `scenario::rules_tests`, which is what keeps a word from rotting.
#![allow(dead_code)]

use std::cell::RefCell;
use std::time::Instant;

use glam::DVec3;
use primitive_shared::types::BlockId;

use crate::audio::{Audio, Sfx};
use crate::engine::camera::Camera;
use crate::logic::chunk_manager::ChunkManager;
use crate::logic::physics::Player;
use crate::settings::ClientSettings;
use crate::ui::chat::Chat;
use crate::ui::lang::Language;

/// What was asked for since the frame last looked.
#[derive(Debug, Clone, PartialEq)]
enum Asked {
    Notice(String),
    Note(String),
    Sound(Sfx),
}

thread_local! {
    static MAILBOX: RefCell<Vec<Asked>> = const { RefCell::new(Vec::new()) };
}

fn post(asked: Asked) {
    MAILBOX.with(|m| {
        let mut m = m.borrow_mut();
        // A loop that posts every frame and a frame that is not running --
        // a minimised window -- must not grow without end. Sixty-four is a
        // second of one notice a frame; anything past it is a bug in the
        // rule, and the newest are what is kept.
        if m.len() >= 64 {
            m.remove(0);
        }
        m.push(asked);
    });
}

/// The banner and the chat log.
pub mod hud {
    /// Shows a line in the banner over the hotbar, where a server's notice
    /// goes, for the banner's usual few seconds. The newest wins.
    pub fn notice(text: &str) {
        super::post(super::Asked::Notice(text.to_string()));
    }

    /// Writes a line into the chat log, as the server's own lines are.
    pub fn note(text: &str) {
        super::post(super::Asked::Note(text.to_string()));
    }
}

/// Sounds, by name.
pub mod sound {
    use crate::audio::Sfx;

    /// Every name [`play`] knows, and the sound it is.
    ///
    /// **Not every sound**: a footfall or a blow is a material and an
    /// impact together (`Sfx::Material`), which is a pair and not a name,
    /// and the world's own loops (wind, rain) belong to the soundscape. What
    /// is here is what a beginner reaches for: the interface's sounds and
    /// the body's.
    pub const NAMES: &[(&str, Sfx)] = &[
        ("click", Sfx::Click),
        ("hover", Sfx::Hover),
        ("back", Sfx::Back),
        ("message", Sfx::Message),
        ("pickup", Sfx::Pickup),
        ("drop", Sfx::Drop),
        ("equip", Sfx::Equip),
        ("craft", Sfx::Craft),
        ("chest_open", Sfx::ChestOpen),
        ("chest_close", Sfx::ChestClose),
        ("ignite", Sfx::Ignite),
        ("swing", Sfx::Swing),
        ("hit", Sfx::Hit),
        ("hurt", Sfx::Hurt),
        ("eat", Sfx::Eat),
        ("drink", Sfx::Drink),
        ("jump", Sfx::Jump),
        ("land", Sfx::Land),
        ("splash", Sfx::Splash),
        ("thunder", Sfx::Thunder),
    ];

    /// Plays a sound that is not anywhere -- the interface's kind, heard
    /// the same wherever the player faces: `sound::play("click")`.
    ///
    /// False, and a line on the console, for a name not in [`NAMES`]: a
    /// typo is not a crash, and not a silence nobody can explain either.
    pub fn play(name: &str) -> bool {
        let wanted = name.trim().to_ascii_lowercase();
        match NAMES.iter().find(|(n, _)| *n == wanted) {
            Some(&(_, sfx)) => {
                super::post(super::Asked::Sound(sfx));
                true
            }
            None => {
                let known: Vec<&str> = NAMES.iter().map(|(n, _)| *n).collect();
                eprintln!("[client rules] there is no sound called \"{name}\" -- the names are {}", known.join(", "));
                false
            }
        }
    }
}

/// What the frame knows, lent to `my_client::every_frame` for the length
/// of the call.
pub struct View<'a> {
    pub(crate) chunks: &'a ChunkManager,
    pub(crate) camera: &'a Camera,
    pub(crate) player: &'a Player,
    pub(crate) settings: &'a ClientSettings,
    pub(crate) health: f32,
}

/// A block the player is looking at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Looked {
    pub at: (i32, i32, i32),
    pub block: BlockId,
    /// Its name in `ALL_BLOCK_IDS`: `"stone"`.
    pub name: &'static str,
}

impl View<'_> {
    /// Where the player's feet are, as this client has them -- predicted,
    /// so a step ahead of the server and corrected if it disagrees.
    pub fn position(&self) -> DVec3 {
        self.player.position
    }

    /// The cell the feet are in.
    pub fn cell(&self) -> (i32, i32, i32) {
        let p = self.player.position.floor();
        (p.x as i32, p.y as i32, p.z as i32)
    }

    /// The block under the crosshair, within reach: what a click would
    /// use. Asks the same raycast the hand does (`aimed_block`), and only
    /// when called.
    pub fn looking_at(&self) -> Option<Looked> {
        crate::aimed_block(self.chunks, self.camera).map(|(at, block)| Looked {
            at,
            block,
            name: primitive_shared::types::block_name(block),
        })
    }

    /// Health as the server last said, 0 to 20.
    pub fn health(&self) -> f32 {
        self.health
    }

    pub fn is_in_water(&self) -> bool {
        self.player.in_water
    }

    /// Every setting, as the settings screen has them.
    pub fn settings(&self) -> &ClientSettings {
        self.settings
    }

    /// The interface language. For a line in two languages:
    /// `if view.language() == Language::Russian { "Темнеет" } else { "Dusk" }`.
    pub fn language(&self) -> Language {
        self.settings.language
    }
}

/// Once a frame: the owner's own hook, then everything asked for since the
/// last frame shown -- in the banner, the log and the speakers a server's
/// notice uses. `chat` is `None` where there is no log (a scenario).
pub(crate) fn frame(view: &View, notice: &mut Option<(String, Instant)>, mut chat: Option<&mut Chat>, audio: &Audio) {
    crate::my_client::every_frame(view);
    let asked = MAILBOX.with(|m| std::mem::take(&mut *m.borrow_mut()));
    let now = Instant::now();
    for asked in asked {
        match asked {
            Asked::Notice(text) => *notice = Some((text, now)),
            Asked::Note(text) => {
                if let Some(chat) = chat.as_deref_mut() {
                    chat.note(&text, now);
                }
            }
            Asked::Sound(sfx) => audio.play(sfx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drained() -> Vec<Asked> {
        MAILBOX.with(|m| std::mem::take(&mut *m.borrow_mut()))
    }

    #[test]
    fn a_notice_a_note_and_a_sound_are_posted_in_the_order_they_were_asked() {
        drained();
        hud::notice("one");
        hud::note("two");
        assert!(sound::play("Click"));
        assert_eq!(
            drained(),
            vec![Asked::Notice("one".into()), Asked::Note("two".into()), Asked::Sound(Sfx::Click)]
        );
    }

    #[test]
    fn an_unknown_sound_is_refused_rather_than_played_as_something_else() {
        drained();
        assert!(!sound::play("klick"));
        assert!(drained().is_empty());
    }

    #[test]
    fn a_rule_that_posts_every_frame_while_nothing_reads_does_not_grow_the_mailbox_for_ever() {
        drained();
        for n in 0..1000 {
            hud::notice(&n.to_string());
        }
        let kept = drained();
        assert_eq!(kept.len(), 64);
        assert_eq!(kept.last(), Some(&Asked::Notice("999".into())), "the newest was the one thrown away");
    }

    #[test]
    fn every_sound_name_is_lower_case_and_named_once() {
        let mut seen = std::collections::HashSet::new();
        for (name, _) in sound::NAMES {
            assert_eq!(*name, name.to_ascii_lowercase());
            assert!(seen.insert(*name), "{name} twice");
        }
    }
}
