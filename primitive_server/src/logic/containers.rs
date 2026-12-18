//! What is inside the chests.
//!
//! ## Why this is not in the world overlay
//!
//! The world stores blocks: a cell is one `u16`, and an edited chunk is
//! a sparse map of those. A chest is the first block whose *contents*
//! matter, and they do not fit in a `u16` -- so they live here, keyed by
//! the position of the block they belong to, and the world goes on
//! storing nothing but ids.
//!
//! That split is worth keeping even though it means two maps to save:
//! the world's overlay is what makes an evicted chunk regenerable, and
//! putting a variable-length payload inside it would make every chunk
//! read touch a structure that is only ever interesting for a handful of
//! cells.
//!
//! ## Why its own file
//!
//! `edits.bin` is versioned, and a version bump makes the server refuse
//! to load an older world -- which for a player means every block they
//! ever placed vanishing. Chests go in `chests.bin` beside it: a world
//! saved before chests existed simply has no such file, which reads as
//! "no chests", which is exactly right. Nothing has to be migrated and
//! nothing can be lost.
//!
//! ## Empty chests are not stored
//!
//! An entry appears when something is put in and disappears when the
//! last thing comes out. A world where every chest ever placed is a
//! permanent map entry is a world whose save grows with construction
//! rather than with contents -- and "is there a chest here" is a
//! question the *block* already answers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use primitive_shared::inventory::Inventory;

/// Its own version, independent of the world's. See the note above.
///
/// **v2 is the wear on a tool.** A slot went from two numbers to three
/// (see `inventory::Stack::damage`), and bincode writes fields by
/// position with no names and no defaults -- so a v1 file read as a v2
/// one is not a file with a missing field, it is a file that decodes
/// into nonsense. Hence the version, and hence `ChestsV1` below, which
/// is what the old shape looked like.
const SAVE_FORMAT_VERSION: u32 = 2;

/// Where a chest is, in global block coordinates.
pub type ChestPos = (i32, i32, i32);

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    chests: Vec<(ChestPos, Inventory)>,
}

// ---- what a chest file written before tools wore out looks like ----
//
// A minimal copy of the old shape, kept here rather than anywhere more
// general because this is the only thing that reads it. It exists for
// one reason: **losing a chest is losing everything a player owns**, so
// a world saved by the last build has to open in this one.

#[derive(Deserialize)]
struct StackV1 {
    block: primitive_shared::types::BlockId,
    count: u32,
}

#[derive(Deserialize)]
struct InventoryV1 {
    slots: Vec<Option<StackV1>>,
}

#[derive(Deserialize)]
struct SaveFileV1 {
    /// Read past rather than used: the version has already been decoded
    /// on its own to decide which shape to read, and bincode has to be
    /// told about every field in the order they were written.
    #[allow(dead_code)]
    version: u32,
    chests: Vec<(ChestPos, InventoryV1)>,
}

impl From<InventoryV1> for Inventory {
    fn from(old: InventoryV1) -> Self {
        let mut inventory = Inventory::chest();
        for (slot, held) in old.slots.into_iter().enumerate() {
            if let Some(stack) = held {
                // Unworn: a tool out of an older save has had a hard
                // life and no record of it, and a fresh one is the
                // generous reading.
                inventory.put_in_slot(
                    slot,
                    primitive_shared::inventory::Stack::new(stack.block, stack.count),
                );
            }
        }
        inventory
    }
}

#[derive(Default)]
pub struct Chests {
    contents: HashMap<ChestPos, Inventory>,
    /// Set whenever something changes, cleared by a save. The autosave
    /// asks before writing, so a world nobody is storing anything in
    /// costs no disk at all.
    dirty: bool,
}

impl Chests {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.contents.len()
    }

    #[allow(dead_code)] // companion to len(), used by tests
    pub fn is_empty(&self) -> bool {
        self.contents.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// What is in the chest at `at`. An empty chest has no entry, so
    /// this answers with an empty inventory rather than `None` -- the
    /// caller wants something to show the player either way.
    pub fn contents(&self, at: ChestPos) -> Inventory {
        // `Inventory::chest`, not `default`: a box in the world is
        // `CHEST_SLOTS` long and a player's pack is not, and an empty
        // chest that answered with a pack-sized one would be a chest
        // that shrank the first time somebody opened it.
        self.contents.get(&at).cloned().unwrap_or_else(Inventory::chest)
    }

    /// Is there anything at all in the container at `at`?
    ///
    /// Cheaper than `contents`, which clones forty slots, and the
    /// question a periodic pass actually asks -- see `drying`, which
    /// uses it to notice that a frame has been emptied.
    pub fn holds_anything(&self, at: ChestPos) -> bool {
        self.contents.contains_key(&at)
    }

    /// Where every container holding something is.
    ///
    /// A `Vec` rather than an iterator because every caller is a pass
    /// that *changes* what it is walking -- a rack that finishes a skin
    /// edits the store it was listed from -- and the borrow checker is
    /// right about that. There are tens of these, not thousands: an
    /// empty container has no entry at all (see the note at the top).
    pub fn positions(&self) -> Vec<ChestPos> {
        self.contents.keys().copied().collect()
    }

    /// Runs `edit` against the chest's contents and keeps whatever comes
    /// back, dropping the entry if it came back empty.
    ///
    /// Everything that changes a chest goes through here, which is what
    /// makes "an empty chest is not stored" a property of the type
    /// rather than a rule every caller has to remember.
    pub fn edit<T>(&mut self, at: ChestPos, edit: impl FnOnce(&mut Inventory) -> T) -> T {
        let mut inventory = self.contents.remove(&at).unwrap_or_else(Inventory::chest);
        let result = edit(&mut inventory);
        if !inventory.is_empty() {
            self.contents.insert(at, inventory);
        }
        self.dirty = true;
        result
    }

    /// [`Chests::edit`] for a player's hand at an open chest: **only while the
    /// chest still stands**, asked under this lock. `None` when it does not.
    ///
    /// Why: the gestures asked whether the chest was there, let go, and then
    /// took this lock to move -- and a break in between had spilled the store
    /// and written air, so the move made a new store under nothing (`edit`
    /// makes one for an empty chest, which has none). What went into it was
    /// out of the game until somebody set a chest down on that cell and
    /// found it full. Asked here, under the lock the break's spill takes,
    /// the break either spills what the move put in or finds the move
    /// refused. `edit` itself cannot refuse a missing store: an empty chest
    /// has none, and the first thing put into one makes it.
    pub fn edit_standing<T>(
        &mut self,
        at: ChestPos,
        standing: impl FnOnce() -> bool,
        edit: impl FnOnce(&mut Inventory) -> T,
    ) -> Option<T> {
        standing().then(|| self.edit(at, edit))
    }

    /// Empties a chest and hands back what was in it -- what breaking
    /// the block spills into the world.
    pub fn take(&mut self, at: ChestPos) -> Option<Inventory> {
        let taken = self.contents.remove(&at);
        if taken.is_some() {
            self.dirty = true;
        }
        taken
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("chests.bin")
    }

    /// Writes the chests out. Atomic, like the world save: a temp file
    /// and a rename, so a crash mid-write cannot leave a truncated one.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut chests: Vec<(ChestPos, Inventory)> = self
            .contents
            .iter()
            .map(|(&at, inventory)| (at, inventory.clone()))
            .collect();
        // Stable file bytes for the same world, so a save with nothing
        // changed produces an identical file.
        chests.sort_by_key(|&(at, _)| at);
        let count = chests.len();

        let payload = SaveFile {
            version: SAVE_FORMAT_VERSION,
            chests,
        };
        let bytes = bincode::serialize(&payload)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        crate::stores::put(&final_path, &bytes)?;
        self.dirty = false;
        Ok(count)
    }

    /// Reads them back. A missing file is not an error: it is a world
    /// from before chests existed, or one nobody has stored anything in.
    ///
    /// A file this build cannot read is refused rather than ignored --
    /// starting up and quietly presenting every chest as empty is how a
    /// player loses everything they own without being told.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        // The version is the first field of both shapes, so it can be
        // read before deciding which shape this is.
        let version: u32 = bincode::deserialize(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let save: SaveFile = match version {
            SAVE_FORMAT_VERSION => bincode::deserialize(&bytes)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?,
            1 => {
                let old: SaveFileV1 = bincode::deserialize(&bytes)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                SaveFile {
                    version: SAVE_FORMAT_VERSION,
                    chests: old
                        .chests
                        .into_iter()
                        .map(|(at, inventory)| (at, inventory.into()))
                        .collect(),
                }
            }
            other => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!(
                        "chest save is format v{other}, this server speaks v{SAVE_FORMAT_VERSION}"
                    ),
                ))
            }
        };
        self.contents.clear();
        for (at, mut inventory) in save.chests {
            // The file is on a disk an operator can edit, and slot
            // counts change between versions.
            inventory.sanitize();
            if !inventory.is_empty() {
                self.contents.insert(at, inventory);
            }
        }
        self.dirty = false;
        Ok(self.contents.len())
    }
}

#[cfg(test)]
#[path = "containers_tests.rs"]
mod tests;
