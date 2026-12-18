//! The walk a player made while carrying a map, and the marks they left.
//!
//! ## What a map knows, and why the server knows it
//!
//! A map (`types::BLOCK_MAP`) shows the land the player has *been* to, not
//! the land their client happened to be sent. Those two used to be the
//! same thing -- the client surveyed every chunk that arrived and drew all
//! of it -- and the difference is the whole feature: a view distance is a
//! machine setting, and a map drawn from it would be a map that got bigger
//! when you bought a better computer.
//!
//! So the record is the server's, kept in the player's profile
//! (`profiles::Profile::trail`), sent to the client on join and extended a
//! cell at a time as they walk. The client still draws the picture from
//! its own survey of the chunks (`logic::map`) -- the server does not send
//! terrain twice -- but it draws **only inside this**. The two together
//! are "a circle around the path", which is what a map of a walk is.
//!
//! ## Only while a map is carried
//!
//! [`Trail::walk`] is called with what the player is carrying, and it does
//! nothing without a map in the pack. That is the decision the item
//! exists to create: the hide is weight and a slot and it goes with your
//! body, and the alternative -- record everything always, draw it once a
//! map is made -- would make the map a thing you craft *after* the
//! journey, at which point it is a reward for having travelled rather than
//! a tool for travelling.
//!
//! ## How it is kept: cells, not blocks
//!
//! One bit a [`CELL`]-block square, as a set of cell coordinates. A walk
//! of a kilometre with [`SIGHT`] to each side is about
//! `1000 * 2 * SIGHT / CELL²` cells -- a few thousand, forty kilobytes of
//! `i32` pairs before the file even packs them. A bitmap of the world
//! would be a bitmap of a world with no edges; a list of exact positions
//! would grow forever at twenty a second.
//!
//! Rejected: keeping the *chunks* the player was in (16 blocks, free to
//! index). A chunk is too coarse to read as a path -- a player who crosses
//! a corner reveals 256 blocks of land they never saw -- and too coarse in
//! the other direction as well: the circle a walk clears would come out as
//! a staircase. Eight is half a chunk, so the boundaries still line up
//! with everything else in the game, and the staircase is below what the
//! eye picks out at the zoom a map is read at.
//!
//! ## The marks
//!
//! A cairn piled or a blaze cut goes on the map **if the player was
//! carrying a map at the time** -- the trail's own rule, for the trail's
//! reason. What is stored is the cell, the kind and the name; what is not
//! stored is any live link to the block, so a cairn somebody takes apart
//! leaves its mark on the maps of everyone who wrote it down until they go
//! back and see (`Trail::forget_mark`). That is a hand-drawn map's
//! behaviour and it is the honest one: the paper does not know.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::inventory::Inventory;
use crate::types::{block_kind, BlockId, BLOCK_BLAZE, BLOCK_CAIRN, BLOCK_MAP};

/// How many blocks across one cell of the record is.
///
/// Half a chunk. See the module note for why not a whole one.
pub const CELL: i32 = 8;

/// How far to each side of the path is filled in, in blocks.
///
/// **What a walker takes in, not what the client was sent.** Forty-eight
/// is three chunks, comfortably inside every view distance the game
/// offers, so the picture is never short of the survey that draws it --
/// a trail wider than the streamed chunks would be a trail with holes in
/// it that fill in later, which reads as a broken map rather than as a
/// distant hill.
///
/// It is also about what you can honestly say you looked at from a path:
/// far enough that a walk down a valley puts both its sides on the paper,
/// near enough that the far ridge is somewhere you still have to go.
pub const SIGHT: i32 = 48;

/// What a mark on the map was in the world.
///
/// Two, and the difference is drawn (`ui::map_screen`): they are put down
/// in different places for different prices and a player wants to know
/// which of their marks is the heap of stones on the moor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkKind {
    Cairn,
    Blaze,
}

impl MarkKind {
    /// Which mark a block is, if it is one.
    pub fn of(block: BlockId) -> Option<MarkKind> {
        match block_kind(block) {
            BLOCK_CAIRN => Some(MarkKind::Cairn),
            BLOCK_BLAZE => Some(MarkKind::Blaze),
            _ => None,
        }
    }
}

/// The longest name a mark keeps, in characters: about what fits beside
/// a mark on a phone's map at the size it is drawn.
pub const MARK_NAME_CHARS: usize = 24;

/// One thing a player wrote down.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The cell of the block in the world.
    pub at: (i32, i32, i32),
    pub kind: MarkKind,
    /// What the player called it; empty for one they did not name.
    pub name: String,
}

/// Where a player has been with a map, and what they marked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trail {
    /// The cells walked, in `CELL` units, sorted -- so the profile's bytes
    /// are the same for the same walk and a save with nothing new in it
    /// compares equal.
    cells: BTreeSet<(i32, i32)>,
    marks: Vec<Mark>,
}

/// Is there a map in this pack?
///
/// The hand is part of the pack here, and deliberately: a map held out in
/// front of you is emphatically being carried. See `BLOCK_MAP`.
pub fn carries_map(inventory: &Inventory) -> bool {
    inventory
        .slots()
        .iter()
        .flatten()
        .any(|stack| block_kind(stack.block) == BLOCK_MAP)
}

/// Which cell a world position falls in.
///
/// Floor division, not a truncation: `-1 / 8` is zero in Rust and the cell
/// west of the origin is `-1`. Getting this wrong puts a seam down the
/// axis of the world that nobody finds until somebody walks across it.
pub fn cell_of(x: i32, z: i32) -> (i32, i32) {
    (x.div_euclid(CELL), z.div_euclid(CELL))
}

impl Trail {
    /// How many cells have been walked. For the log and the tests.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Every cell walked, for the wire and the file.
    pub fn cells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.cells.iter().copied()
    }

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// Is this block position somewhere the player has walked?
    pub fn knows(&self, x: i32, z: i32) -> bool {
        self.cells.contains(&cell_of(x, z))
    }

    /// Has the player walked any cell in the column `cx` from row `cz0`
    /// to row `cz1`, both ends included?
    ///
    /// A range over the sorted set rather than a question a cell: the
    /// map asks this of squares hundreds of cells across that are mostly
    /// empty (`ui::map_sketch`), and a column of a square is one lookup
    /// this way and a hundred the other.
    pub fn knows_any_in_column(&self, cx: i32, cz0: i32, cz1: i32) -> bool {
        cz0 <= cz1 && self.cells.range((cx, cz0)..=(cx, cz1)).next().is_some()
    }

    /// Takes in cells the trail did not have. Answers the new ones, so a
    /// caller can send exactly those and nothing else.
    pub fn absorb(&mut self, cells: impl IntoIterator<Item = (i32, i32)>) -> Vec<(i32, i32)> {
        cells.into_iter().filter(|&cell| self.cells.insert(cell)).collect()
    }

    /// The player is at `(x, z)` carrying `inventory`. Answers the cells
    /// this added, which is nothing at all on the great majority of calls
    /// -- a player standing still, or walking inside a cell they have
    /// already been in.
    ///
    /// **A disc, not a square.** The corner of a square is `SIGHT * 1.41`
    /// away, and a map whose cleared area is square gives away that it is
    /// drawn by a machine: the eye reads the corners immediately. The test
    /// `the_walk_fills_a_circle_and_not_a_square` says so.
    pub fn walk(&mut self, x: i32, z: i32, inventory: &Inventory) -> Vec<(i32, i32)> {
        if !carries_map(inventory) {
            return Vec::new();
        }
        let (cx, cz) = cell_of(x, z);
        // In cells, rounded up, so the disc's edge is not clipped by the
        // grid the record is kept on.
        let reach = SIGHT.div_euclid(CELL) + 1;
        let mut added = Vec::new();
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                // Measured from the player to the *middle* of the cell, in
                // blocks: a cell is counted walked when most of it is
                // inside the circle rather than when its corner clips it.
                let mx = (cx + dx) * CELL + CELL / 2 - x;
                let mz = (cz + dz) * CELL + CELL / 2 - z;
                if mx * mx + mz * mz > SIGHT * SIGHT {
                    continue;
                }
                if self.cells.insert((cx + dx, cz + dz)) {
                    added.push((cx + dx, cz + dz));
                }
            }
        }
        added
    }

    /// Writes a mark down, if the player is carrying a map. Answers it, so
    /// a caller can send exactly what was written.
    ///
    /// A mark already at that cell is left alone rather than replaced: it
    /// is the same block, and replacing it would throw away the name.
    pub fn mark(&mut self, at: (i32, i32, i32), kind: MarkKind, inventory: &Inventory) -> Option<Mark> {
        if !carries_map(inventory) || self.marks.iter().any(|mark| mark.at == at) {
            return None;
        }
        // The cell a mark stands in is walked by definition -- you were
        // there to put it there -- and saying so here means a mark is never
        // drawn on unseen ground, which would look like a bug in the map
        // rather than like a mark.
        self.cells.insert(cell_of(at.0, at.2));
        let mark = Mark { at, kind, name: String::new() };
        self.marks.push(mark.clone());
        Some(mark)
    }

    /// Names the mark at `at`. Answers whether anything changed.
    pub fn name_mark(&mut self, at: (i32, i32, i32), name: &str) -> bool {
        let name: String = name.trim().chars().take(MARK_NAME_CHARS).collect();
        let Some(mark) = self.marks.iter_mut().find(|mark| mark.at == at) else {
            return false;
        };
        if mark.name == name {
            return false;
        }
        mark.name = name;
        true
    }

    /// Rubs a mark out: the player went back and the heap was gone.
    /// Answers whether there was one.
    pub fn forget_mark(&mut self, at: (i32, i32, i32)) -> bool {
        let before = self.marks.len();
        self.marks.retain(|mark| mark.at != at);
        self.marks.len() != before
    }

    /// Puts marks in wholesale: the wire's arrival, and the file's.
    pub fn absorb_marks(&mut self, marks: impl IntoIterator<Item = Mark>) {
        for mark in marks {
            if let Some(old) = self.marks.iter_mut().find(|old| old.at == mark.at) {
                *old = mark;
            } else {
                self.marks.push(mark);
            }
        }
    }
}

#[cfg(test)]
#[path = "trail_tests.rs"]
mod tests;
