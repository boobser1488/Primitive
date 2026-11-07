//! The strokes each mortar has had, on the server.
//!
//! What is in a mortar and whether it is paste is in its block id
//! (`primitive_shared::mortar`); how far the pounding has got is not, because
//! there are no bits left for it. It lives here, in memory and **not saved**,
//! for `smelting`'s reason: a restart costs at most the half minute of
//! strokes a bowl of stones wants, and never a handful of what was in it.
//!
//! And the clock each bowl keeps, so a stroke sooner than
//! `mortar::STROKE_FLOOR_SECONDS` after the last one at the same bowl does
//! not count: per bowl and not per player, because two players at one bowl
//! are two arms on one pestle, which is still one pestle.

use std::collections::HashMap;
use std::time::Instant;

use primitive_shared::mortar::STROKE_FLOOR_SECONDS;

type Cell = (i32, i32, i32);

/// Every bowl being pounded, by its cell.
#[derive(Default)]
pub struct Mortars {
    bowls: HashMap<Cell, Bowl>,
}

#[derive(Clone, Copy)]
struct Bowl {
    done: u32,
    last: Instant,
}

impl Mortars {
    pub fn new() -> Self {
        Self::default()
    }

    /// One stroke at the bowl at `at`, at `now`: how many it has had, this
    /// one included -- or `None` if it came sooner than the arm can swing
    /// after the last, and does not count.
    pub fn stroke(&mut self, at: Cell, now: Instant) -> Option<u32> {
        match self.bowls.get_mut(&at) {
            Some(bowl) => {
                if now.saturating_duration_since(bowl.last).as_secs_f32() < STROKE_FLOOR_SECONDS {
                    return None;
                }
                bowl.done += 1;
                bowl.last = now;
                Some(bowl.done)
            }
            None => {
                self.bowls.insert(at, Bowl { done: 1, last: now });
                Some(1)
            }
        }
    }

    /// The bowl is paste, empty or gone: its count starts again at nothing.
    pub fn forget(&mut self, at: Cell) {
        self.bowls.remove(&at);
    }

    /// The last stroke at `at` put back a second, as if the arm had swung
    /// at its own rhythm since: for a test that pounds a bowl without
    /// waiting out the floor in real time.
    #[cfg(test)]
    pub(crate) fn let_the_arm_swing(&mut self, at: Cell) {
        if let Some(bowl) = self.bowls.get_mut(&at) {
            bowl.last = bowl.last.checked_sub(std::time::Duration::from_secs(1)).unwrap_or(bowl.last);
        }
    }

    /// Strokes the bowl at `at` has had.
    pub fn done(&self, at: Cell) -> u32 {
        self.bowls.get(&at).map_or(0, |b| b.done)
    }
}

#[cfg(test)]
#[path = "mortars_tests.rs"]
mod tests;
