//! **Обдумывание**: the one unknown recipe a player is thinking over.
//!
//! The owner's plan: pick a recipe the book does not know yet, think it
//! over while doing other things, and it is learned after a time that
//! suits it -- sooner in comfort and with a full belly, slower or not at
//! all while busy. This module is only what is *stored*: which recipe, and
//! how far the thinking has got. How fast it goes is decided with the
//! screen that starts it.
//!
//! ## Decisions already made
//!
//! * **One at a time** (`Mind::pondering` is an `Option`): the owner's
//!   answer. A list of half-thought recipes would make thinking a queue to
//!   fill rather than a choice.
//! * **The recipe is its output's block kind**, not a recipe index, for
//!   the reason `discovery` gives: an index is silently rewired by an
//!   update that inserts a row, a block id is not.
//! * **Progress is a fraction, 0..1**, not seconds: what a recipe's
//!   thinking time is will be tuned, and a save in seconds would turn every
//!   retune into players who are suddenly done or suddenly further away.

use serde::{Deserialize, Serialize};

use crate::types::{block_kind, BlockId};

/// A recipe being thought over.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pondering {
    /// The block kind the recipe makes.
    pub recipe: BlockId,
    /// 0 just begun .. 1 understood.
    pub progress: f32,
}

impl Pondering {
    /// A thought just begun.
    pub fn new(recipe: BlockId) -> Pondering {
        Pondering { recipe: block_kind(recipe), progress: 0.0 }
    }

    /// Whether the thinking is finished.
    pub fn is_done(&self) -> bool {
        self.progress >= 1.0
    }

    /// Repairs what came off a file. Answers whether anything worth
    /// keeping is left: a progress that is not a number is not a thought
    /// half-finished, it is no thought.
    pub fn sanitize(&mut self) -> bool {
        if !self.progress.is_finite() {
            return false;
        }
        self.recipe = block_kind(self.recipe);
        self.progress = self.progress.clamp(0.0, 1.0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thought_begins_at_nothing_and_is_done_only_at_the_end() {
        let mut thought = Pondering::new(crate::types::BLOCK_STONE);
        assert!(!thought.is_done());
        thought.progress = 0.99;
        assert!(!thought.is_done());
        thought.progress = 1.0;
        assert!(thought.is_done());
    }

    #[test]
    fn a_progress_off_a_file_is_put_back_in_range() {
        let mut thought = Pondering { recipe: crate::types::BLOCK_STONE, progress: 7.0 };
        assert!(thought.sanitize());
        assert_eq!(thought.progress, 1.0);
        thought.progress = -2.0;
        assert!(thought.sanitize());
        assert_eq!(thought.progress, 0.0);
        thought.progress = f32::INFINITY;
        assert!(!thought.sanitize());
    }
}
