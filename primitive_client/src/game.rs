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
    /// The edits this client asked for and has not heard back about: a cell,
    /// and `Some(block)` for a placement or `None` for a break. What tells a
    /// `BlockUpdate` that *confirms* this player's edit from one that is
    /// somebody else's, or the server putting a refused one back.
    static ASKED: RefCell<Vec<AskedEdit>> = const { RefCell::new(Vec::new()) };
    /// What was in the hand at the last frame, for `on_hotbar_changed`.
    static HAND: std::cell::Cell<Option<(usize, BlockId)>> = const { std::cell::Cell::new(None) };
    /// The interface language, as the last frame had it, for [`item_name`].
    static LANGUAGE: std::cell::Cell<Language> = const { std::cell::Cell::new(Language::Russian) };
}

/// What the owner's client hooks were called with, in a test build: the
/// scenarios ask this rather than the hooks themselves, which are the
/// owner's file and ship empty. Recorded at the call, so a test that sees
/// `Blow` here has seen `my_client::on_blow` called with it.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Heard {
    Blow((i32, i32, i32), BlockId),
    Broke((i32, i32, i32), BlockId),
    Placed((i32, i32, i32), BlockId),
    Damage(f32),
    Hand(usize, BlockId),
}

#[cfg(test)]
thread_local! {
    pub(crate) static HEARD: RefCell<Vec<Heard>> = const { RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn note(heard: Heard) {
    HEARD.with(|h| h.borrow_mut().push(heard));
}

/// One edit asked for: the cell, `Some(block)` for a placement or `None` for
/// a break, and when.
type AskedEdit = ((i32, i32, i32), Option<BlockId>, Instant);

/// How long an edit asked for is waited on before it is forgotten. A
/// confirmation is a round trip; ten seconds is a server that dropped it.
const ASKED_FOR: std::time::Duration = std::time::Duration::from_secs(10);

/// Remembers an edit this client asked for. From `request_break` and the
/// placement's `SetBlock` -- the two places a player's edit leaves.
pub(crate) fn asked(cell: (i32, i32, i32), placing: Option<BlockId>) {
    let now = Instant::now();
    ASKED.with(|a| {
        let mut a = a.borrow_mut();
        a.retain(|&(at, _, when)| at != cell && now.duration_since(when) < ASKED_FOR);
        // Bounded for `post`'s reason: a server that never answers must
        // not grow this for ever.
        if a.len() >= 64 {
            a.remove(0);
        }
        a.push((cell, placing, now));
    });
}

/// Whether this client asked to break `cell` and has not heard back -- the
/// question `turf_under_my_break` asks before the answer is applied.
pub(crate) fn is_my_break(cell: (i32, i32, i32)) -> bool {
    ASKED.with(|a| a.borrow().iter().any(|&(at, placing, _)| at == cell && placing.is_none()))
}

/// A cell changed on the server's word: `old` is what this client had there
/// (read before the change is applied), `new` what the server says. If it
/// is the edit this player asked for, the owner's hook hears it --
/// `on_break_confirmed` or `on_place_confirmed`. **Called where the change
/// is applied** (`drain_network`'s `BlockUpdate` arms and the scenario's
/// `apply`), the same line the chips and the noise of a break come from, so
/// the hook and what the player sees and hears cannot disagree.
pub(crate) fn block_changed(cell: (i32, i32, i32), old: Option<BlockId>, new: BlockId) {
    use primitive_shared::types::{block_kind, is_air};
    let waiting = ASKED.with(|a| a.borrow().iter().find(|(at, _, _)| *at == cell).map(|&(_, placing, _)| placing));
    let Some(placing) = waiting else { return };
    let confirmed = match placing {
        // A break is confirmed by the cell becoming something else -- air,
        // or what a picked bush leaves (`blocks::BlockDef::leaves_behind`).
        // The cell sent back as it was is a refusal, and not a break.
        None => old.is_some_and(|old| !is_air(old) && old != new),
        Some(block) => !is_air(new) && block_kind(new) == block_kind(block),
    };
    ASKED.with(|a| a.borrow_mut().retain(|(at, _, _)| *at != cell));
    if !confirmed {
        return;
    }
    match (placing, old) {
        (None, Some(old)) => {
            #[cfg(test)]
            note(Heard::Broke(cell, old));
            crate::my_client::on_break_confirmed(cell, old);
        }
        _ => {
            #[cfg(test)]
            note(Heard::Placed(cell, new));
            crate::my_client::on_place_confirmed(cell, new);
        }
    }
}

/// A swing landed on a block. **From the soundscape's own dig knock**
/// (`Soundscape::digging`), the one moment the dig sound and the arm's
/// blow already share -- a second clock for the hook would drift off the
/// arm the way the first knock did (`hand::impact_at`).
pub(crate) fn blow_landed(cell: (i32, i32, i32), block: BlockId) {
    #[cfg(test)]
    note(Heard::Blow(cell, block));
    crate::my_client::on_blow(cell, block);
}

/// Health went down by `amount`, on the server's word. From the `Health`
/// arm, where the bar's ghost and the screen's kick are started.
pub(crate) fn damaged(amount: f32) {
    if amount > 0.0 && amount.is_finite() {
        #[cfg(test)]
        note(Heard::Damage(amount));
        crate::my_client::on_damage(amount);
    }
}

/// What a thing is called, in the language the player chose:
/// `game::item_name("stone")` is «Камень» on a Russian screen. The name for
/// a line a rule shows (`hud::notice`). An unknown name is said back as it
/// was asked, readable, rather than as nothing.
pub fn item_name(name: &str) -> String {
    item_name_in(name, LANGUAGE.with(std::cell::Cell::get))
}

/// [`item_name`] in a language of the caller's choosing.
pub fn item_name_in(name: &str, language: Language) -> String {
    let id = name.trim().to_ascii_lowercase().replace(' ', "_");
    match primitive_shared::types::ALL_BLOCK_IDS.iter().find(|(_, n)| *n == id) {
        Some(&(block, _)) => crate::ui::names::block(block, language).into_owned(),
        None => crate::ui::lang::readable(&id),
    }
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
    /// The hotbar slot selected and what is in it (`BLOCK_AIR` for nothing).
    pub(crate) slot: usize,
    pub(crate) holding: BlockId,
    /// Stamina, 0..1, as this client keeps it (`logic::stamina`).
    pub(crate) stamina: f32,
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

    /// Выбранная ячейка хотбара. / Which hotbar slot is selected.
    pub fn hotbar_slot(&self) -> usize {
        self.slot
    }

    /// Что в руке (воздух — пусто). / What is in the hand; air for nothing.
    pub fn holding(&self) -> BlockId {
        self.holding
    }

    /// Выносливость 0..1. / Stamina, 0 (spent) to 1 (fresh).
    ///
    /// **The client's own number**, because the client is where stamina is
    /// kept: spent by the swing and the sprint frame by frame, and refilled
    /// at the rate the server's word on the body allows. The server keeps
    /// none (`primitive_server::game::Body`'s note says why), so this is the
    /// only place a rule can read it.
    pub fn stamina(&self) -> f32 {
        self.stamina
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
    LANGUAGE.with(|l| l.set(view.settings.language));
    // The hand, compared with the last frame's: a new slot, or the same
    // slot with something else in it (a tool that broke, the last of a
    // stack eaten). Not on the first frame, which is not a change.
    let hand = (view.slot, view.holding);
    if let Some(was) = HAND.with(|h| h.replace(Some(hand))) {
        if was != hand {
            #[cfg(test)]
            note(Heard::Hand(view.slot, view.holding));
            crate::my_client::on_hotbar_changed(view.slot, view.holding);
        }
    }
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
