//! How well a player knows each living and lying thing in the world.
//!
//! The owner's journal (beasts, birds, fish, plants, stones, ores) is
//! **earned**: an entry is a silhouette and a name once the thing has been
//! seen from afar, its habits once it has been watched up close, its yields
//! and dangers once it has been hunted, butchered, picked or smelted. This
//! module is that ladder and its rules; there is no screen yet.
//!
//! ## What an entry is keyed by
//!
//! A [`Subject`] is a creature's `Species` or a block's *kind*
//! (`types::block_kind`) -- the same key the recipe book uses, for the
//! reason `discovery` gives: a block id survives an update, an index into
//! a table does not. Rejected: one id space for all six sections. The
//! sections are a question the screen asks (is this block a stone or an
//! ore?) and can answer from the block's own rows; baking the answer into
//! the save would have made a block that changes section an orphan.
//!
//! ## The rules
//!
//! * Knowledge only rises ([`Bestiary::learn`]). Forgetting a beast's
//!   habits is not a decision anybody wants to make.
//! * Seeing and watching ([`watched`]) is a matter of distance and of time,
//!   and **intellect** shortens the time ([`observe_seconds`]) -- the
//!   owner's "intellect speeds it up", put where it costs no screen.
//! * A friend's journal copies **at most what can be read**
//!   ([`Bestiary::copy_from`]): a page about a boar can tell you its
//!   habits, but having butchered one is not a thing a page can give you.
//!   Rejected: copying whole, which would make one hunter's journal the
//!   whole server's and the top rung something nobody earns.

use serde::{Deserialize, Serialize};

use crate::animals::Species;
use crate::types::{block_kind, BlockId};

/// What an entry is about. **Appended to, never reordered**: the variant
/// index is the save format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Subject {
    /// A beast, bird or fish.
    Creature(Species),
    /// A plant, stone or ore, by its kind. Build it with [`Subject::block`]
    /// so the kind, not one variant of it, is the key.
    Block(BlockId),
}

impl Subject {
    /// The entry for a block, whatever variant of it was in hand.
    pub fn block(block: BlockId) -> Subject {
        Subject::Block(block_kind(block))
    }
}

/// How well something is known. Ordered: each rung includes the ones below.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Knowledge {
    /// Seen from afar: a silhouette and a name.
    Seen,
    /// Watched up close: its habits, where and when it is found.
    Observed,
    /// Hunted, butchered, tamed, picked, smelted or grown: what it gives
    /// and what it costs.
    Handled,
}

/// How far off a thing can be and still count as seen, in blocks. About
/// the distance a silhouette stops being a smudge in fog-free air.
pub const SEEN_WITHIN: f32 = 48.0;
/// How close a thing must be to be watched rather than merely seen.
pub const OBSERVED_WITHIN: f32 = 10.0;
/// How long an ordinary mind must watch a thing up close to learn its
/// habits, in seconds. Long enough to be a choice -- stand still near a
/// boar or walk on -- and short enough not to be a chore.
pub const OBSERVE_SECONDS: f32 = 20.0;

/// How long a mind of this intellect (0..=1) must watch up close.
///
/// From half again as long for the dullest to half as long for the
/// sharpest, linearly: intellect is worth the same at every step, which
/// keeps it a trait rather than a threshold.
pub fn observe_seconds(intellect: f32) -> f32 {
    let intellect = if intellect.is_finite() { intellect.clamp(0.0, 1.0) } else { 0.0 };
    OBSERVE_SECONDS * (1.5 - intellect)
}

/// What watching something at `distance` for `seconds` teaches, if
/// anything.
pub fn watched(distance: f32, seconds: f32, intellect: f32) -> Option<Knowledge> {
    if !distance.is_finite() || distance > SEEN_WITHIN {
        return None;
    }
    if distance <= OBSERVED_WITHIN && seconds >= observe_seconds(intellect) {
        Some(Knowledge::Observed)
    } else {
        Some(Knowledge::Seen)
    }
}

/// What breaking `block` out of the world teaches by hand, if anything:
/// an **ore**, a **living rock** -- by the rock, not the rubble, so breaking
/// granite and breaking a granite pebble are not two entries and the pebble
/// is not one at all -- or a **flower** cut where it grew.
///
/// Rubble is left out on purpose: a pile of gravel says nothing about the
/// rock it came from that the face of the rock did not, and sand is two
/// rocks' sand (`ground::rock_of`), so counting it would credit the wrong
/// one. Everything built (planks, bricks, a placed log) is left out because
/// a journal of the living world has no page for it.
pub fn handled_by_breaking(block: BlockId) -> Option<Subject> {
    if crate::lode::is_ore(block) || crate::types::is_flower(block) {
        return Some(Subject::block(block));
    }
    match crate::ground::rock_of(block) {
        Some((rock, None)) => Some(Subject::block(rock.stone)),
        _ => None,
    }
}

/// Every entry a player has earned.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bestiary {
    /// In the order they were first learned, which is the only order a
    /// journal with no screen yet has to keep. A few hundred at most, so a
    /// list searched end to end is the whole of the cost.
    entries: Vec<(Subject, Knowledge)>,
}

impl Bestiary {
    /// What is known of `subject`, if anything.
    pub fn knows(&self, subject: Subject) -> Option<Knowledge> {
        self.entries.iter().find(|(s, _)| *s == subject).map(|(_, k)| *k)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[(Subject, Knowledge)] {
        &self.entries
    }

    /// Records that `subject` is now known at least this well. Answers
    /// whether that was news -- a new entry or a higher rung.
    pub fn learn(&mut self, subject: Subject, knowledge: Knowledge) -> bool {
        let subject = match subject {
            Subject::Block(block) => Subject::block(block),
            creature => creature,
        };
        match self.entries.iter_mut().find(|(s, _)| *s == subject) {
            Some((_, known)) if *known >= knowledge => false,
            Some((_, known)) => {
                *known = knowledge;
                true
            }
            None => {
                self.entries.push((subject, knowledge));
                true
            }
        }
    }

    /// Reads a friend's journal into this one. Nothing past
    /// [`Knowledge::Observed`] comes across -- see the module docs. Answers
    /// how many entries were news.
    pub fn copy_from(&mut self, other: &Bestiary) -> usize {
        other
            .entries
            .iter()
            .filter(|(subject, knowledge)| self.learn(*subject, (*knowledge).min(Knowledge::Observed)))
            .count()
    }

    /// Repairs what came off a file: each subject once, by kind, at the
    /// highest rung any copy of it claimed.
    pub fn sanitize(&mut self) {
        let old = std::mem::take(&mut self.entries);
        for (subject, knowledge) in old {
            self.learn(subject, knowledge);
        }
    }
}

#[cfg(test)]
#[path = "bestiary_tests.rs"]
mod tests;
