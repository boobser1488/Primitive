//! Carrion: what happens to a kill nobody came back for.
//!
//! A carcass is a block (see `primitive_shared::animals`), and until now
//! it was a block that waited forever. A deer shot on the first evening
//! was still lying there a week later, as good as the hour it fell,
//! which quietly made the whole butchering mechanic optional: there was
//! never a reason to do the work *now*.
//!
//! So a carcass spoils. Five steps of the rot clock -- the same clock
//! the meat in a pack ages on, `logic::rot`, and therefore the same
//! promise about what a day is -- and what is left of it is bones, the
//! skin, and a lump of carrion worth eating only by someone who has run
//! out of choices (`animals::Species::spoils_into`).
//!
//! ## Where the age lives
//!
//! In a map here, keyed by cell, saved to `carrion.bin` beside the
//! fires. **Not in the block id**, which is where every other piece of
//! per-cell state in this game has gone, and the reason is that the
//! carcass has already spent its variant field: those three bits are
//! the *stage of butchering*, and a carcass that forgot how far it had
//! been cut in order to remember how old it was would be a worse game
//! than one that never rotted.
//!
//! ## How a carcass is found again
//!
//! The same two ways a fire is (`logic::fire`): the file, and the queue
//! of changed cells that `notify_mechanics` feeds. A carcass this
//! server has never seen -- one laid by an older build, or by a mod --
//! joins the map the first time anything happens in its cell, fresh.
//! That is generous in the player's favour and it is the direction to
//! be wrong in: the alternative is scanning loaded chunks for carcasses
//! four times a day, which is a hundred million cells to find, usually,
//! none.
//!
//! A cell in the map that is no longer a carcass has been butchered,
//! broken or built over, and its entry goes. Nothing here reads the
//! world except through `cached_block`, so a kill in a chunk nobody has
//! loaded keeps -- the same bargain the chests get, and the reason a
//! far camp is not a punishment.
//!
//! ## The other body
//!
//! A dead *player* is here too (`types::BLOCK_CORPSE`), and that is the
//! whole reason a death leaves a body rather than the backpack it used
//! to leave: a bag is an object the world has no opinion about. It is
//! the same map, the same clock, the same frost and the same
//! reconciliation -- the only thing a corpse does differently is what it
//! becomes at the end, which is bones that still hold the half of the
//! kit the ground could not take (`Spoiled::player_body`, and
//! `types::BLOCK_REMAINS` for the argument about which half).
//!
//! Sharing the mechanism rather than writing a second one was not a
//! tidiness decision. The alternative was a `graves.rs` with its own
//! clock, its own file, its own queue and its own frost rule, and four
//! places to change the day a day stops being a day -- and the first
//! thing to drift would have been the frost, so that a kill in the snow
//! kept and a body in the snow did not.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use primitive_shared::animals::Species;
use primitive_shared::types::BlockId;
use serde::{Deserialize, Serialize};

/// Where a carcass is, in world cells.
pub type CarcassPos = (i32, i32, i32);

/// How many steps of the rot clock a carcass keeps before it is
/// spoiled: the shared crate's, since a hare carried whole goes on ageing in
/// the pack by the same count (`carcass::STEPS_TO_SPOIL`, where the reason
/// for five is written).
pub const STEPS_TO_SPOIL: u8 = primitive_shared::carcass::STEPS_TO_SPOIL;

/// How many steps of the same clock a player's body keeps everything
/// they owned before it becomes bones.
///
/// **Eight: two whole days, and longer than any animal.** The figure is
/// not about how fast meat goes off, it is about how far away a death
/// can be and still be answerable. A player dies at dusk, four hundred
/// blocks out, with no food and no tools -- the trip back is a night to
/// survive, a morning to eat, and a walk; a day and a quarter
/// (`STEPS_TO_SPOIL`) would have had the answer decided before they
/// could stand up, which is the failure mode this whole mechanic exists
/// to avoid. Two days is long enough that hurrying is a *choice* rather
/// than the only move, and short enough that the choice has a cost.
///
/// A body in the frost keeps, exactly as a carcass does: dying in the
/// mountains in winter buys time, which is the one kindness winter
/// offers in this game and is already true of everything else made of
/// meat.
pub const CORPSE_STEPS_TO_ROT: u8 = 8;

const SAVE_FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    carcasses: Vec<(CarcassPos, u8)>,
}

/// What a carcass turned into, for the caller to write into the world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spoiled {
    pub at: CarcassPos,
    /// What to leave on the ground. Already the species' own list --
    /// see `Species::spoils_into`.
    pub leaves: Vec<(BlockId, u32)>,
    /// **What to leave standing**: the animal's own skeleton, in the
    /// cell the carcass was in.
    ///
    /// A carcass used to simply vanish and drop its parts on the grass,
    /// and what a player saw when they came back a day late was two
    /// items lying in a field -- the world tidying up after them rather
    /// than something having happened. See `types::BLOCK_BONES`.
    pub bones: Option<BlockId>,
    /// **This was somebody**, not a deer.
    ///
    /// The caller has one more thing to do for a body than for a kill:
    /// what the corpse was holding is a container keyed by this cell,
    /// and the soft half of it goes with the flesh (`what_the_ground_takes`).
    /// Said as a flag rather than left to be worked out from `bones ==
    /// Some(BLOCK_REMAINS)`, because the day somebody gives a second
    /// thing the same remains is the day a hundred stacks quietly
    /// disappear out of it.
    pub player_body: bool,
}

/// Takes the soft half out of what a corpse was carrying, and answers
/// whether it took anything.
///
/// Run once, at the moment the body becomes bones, and never again --
/// which is why it lives beside the constant that decides *when* rather
/// than in the container store. What goes and what stays is
/// `types::rots_with_a_body`, and the argument for the line it draws is
/// on `types::BLOCK_REMAINS`.
///
/// The slot is emptied where it stands rather than compacted, for the
/// reason the rot pass rewrites food in place: a player who opens their
/// remains should see the gaps where the leather was, not a tidy list
/// that makes them wonder what they are missing.
pub fn what_the_ground_takes(inventory: &mut primitive_shared::inventory::Inventory) -> bool {
    let mut taken = false;
    for slot in 0..inventory.slots().len() {
        let Some(stack) = inventory.slots()[slot] else {
            continue;
        };
        if !primitive_shared::types::rots_with_a_body(stack.block) {
            continue;
        }
        inventory.take_slot(slot);
        taken = true;
    }
    taken
}

/// How old every carcass this server knows about is.
#[derive(Default)]
pub struct Carrion {
    age: HashMap<CarcassPos, u8>,
    /// Cells that changed and have not been looked at yet. Filled by
    /// `on_block_changed`, which may not read the world -- the same
    /// `CellMechanic` contract the fires keep.
    pending: Vec<CarcassPos>,
    dirty: bool,
}

impl Carrion {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.age.len()
    }

    pub fn is_empty(&self) -> bool {
        self.age.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// How far gone the carcass at `at` is, in steps. Zero for one this
    /// has never heard of, which is also what a fresh kill reads as.
    pub fn age_at(&self, at: CarcassPos) -> u8 {
        self.age.get(&at).copied().unwrap_or(0)
    }

    /// **A carcass put down already this old**: a hare carried whole and laid
    /// on a table or a floor (`set_down_item`), whose age in the pack
    /// (`carcass::carried_age`) goes on in the grass. Without this it would be
    /// queued as a new kill at nought, and a hare a day dead set down and
    /// picked up again would be a day younger.
    pub fn lay(&mut self, at: CarcassPos, age: u8) {
        self.age.insert(at, age);
        self.dirty = true;
    }

    /// A cell changed. Queued; the world is not ours to read here.
    pub fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        self.pending.push((gx, gy, gz));
    }

    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Reconciles the queue against the world: new carcasses join at
    /// nothing, and cells that stopped being carcasses drop out.
    ///
    /// Separate from `step` because the two run on different clocks --
    /// this every tick, so a butchered carcass stops being tracked at
    /// once, and the ageing four times a day.
    pub fn reconcile(
        &mut self,
        budget: usize,
        mut block_at: impl FnMut(CarcassPos) -> Option<BlockId>,
    ) {
        let batch: Vec<CarcassPos> = self
            .pending
            .drain(..budget.min(self.pending.len()))
            .collect();
        for at in batch {
            // A cell nobody has loaded says nothing either way. Guessing
            // is how a kill in an evicted chunk gets forgotten by a
            // server that cannot see it.
            let Some(block) = block_at(at) else { continue };
            // A kill or a body -- the one question, asked in one place.
            // See `types::rots_where_it_lies`.
            match (
                primitive_shared::types::rots_where_it_lies(block),
                self.age.contains_key(&at),
            ) {
                (true, false) => {
                    self.age.insert(at, 0);
                    self.dirty = true;
                }
                (false, true) => {
                    self.age.remove(&at);
                    self.dirty = true;
                }
                _ => {}
            }
        }
    }

    /// One step of the rot clock over every carcass. Hands back the
    /// ones that have gone.
    ///
    /// `state_at` answers what is in the cell and how cold it is there:
    /// `None` for a chunk nobody has loaded, which is left alone, and
    /// `Some((block, keeps))` otherwise -- `keeps` being the freezing
    /// test the packs and chests use, so a kill left in the snow keeps
    /// exactly as long as the meat in your bag does. That is the
    /// mechanic: winter is the larder.
    pub fn step(
        &mut self,
        mut state_at: impl FnMut(CarcassPos) -> Option<(BlockId, bool)>,
    ) -> Vec<Spoiled> {
        let mut spoiled = Vec::new();
        let mut gone = Vec::new();
        for (&at, age) in self.age.iter_mut() {
            let Some((block, keeps)) = state_at(at) else {
                continue;
            };
            if !primitive_shared::types::rots_where_it_lies(block) {
                gone.push(at);
                continue;
            }
            if keeps {
                continue;
            }
            *age = age.saturating_add(1);
            self.dirty = true;
            // A player's body keeps longer than any animal, and what it
            // becomes is not an animal's skeleton. Everything before
            // this point -- the clock, the frost, the queue -- is the
            // same for both, which is the point of them sharing a map.
            if primitive_shared::types::block_kind(block)
                == primitive_shared::types::BLOCK_CORPSE
            {
                if *age < CORPSE_STEPS_TO_ROT {
                    continue;
                }
                gone.push(at);
                spoiled.push(Spoiled {
                    at,
                    // Nothing falls on the grass: what the body was
                    // carrying stays *in* it, minus what rotted, and a
                    // heap of drops beside a grave would despawn while
                    // the player was still walking.
                    leaves: Vec::new(),
                    bones: Some(primitive_shared::types::BLOCK_REMAINS),
                    player_body: true,
                });
                continue;
            }
            if *age < STEPS_TO_SPOIL {
                continue;
            }
            gone.push(at);
            let species = Species::of_carcass(block);
            // Only what the knife has not taken yet -- see `spoils_into`.
            let stage = primitive_shared::animals::butchering_stage(block);
            let uncut: Vec<(BlockId, u32)> =
                species.map(|species| species.spoils_into(stage)).unwrap_or_default();
            // The bones are no longer dropped: they *are* the block that
            // stays. Everything else the body was worth still falls on
            // the grass around it.
            let leaves = uncut
                .iter()
                .copied()
                .filter(|&(left, _)| left != primitive_shared::types::BLOCK_BONE)
                .collect();
            // ...and a skeleton only where the bones are still in it. One cut
            // down past them used to stand up again as a frame that breaks
            // into the bones already in the player's pack.
            let bones = species
                .filter(|_| uncut.iter().any(|&(left, _)| left == primitive_shared::types::BLOCK_BONE))
                .map(primitive_shared::types::bones_of)
                // ...lying the way the carcass lay (`carcass::lying_as`), so a
                // carcass that rots does not turn over as it goes.
                .map(|bones| primitive_shared::carcass::lying_as(bones, block));
            spoiled.push(Spoiled {
                at,
                leaves,
                bones,
                player_body: false,
            });
        }
        for at in gone {
            self.age.remove(&at);
            self.dirty = true;
        }
        spoiled
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("carrion.bin")
    }

    /// Writes them out, atomically, the way the fires are written.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut carcasses: Vec<(CarcassPos, u8)> =
            self.age.iter().map(|(&at, &age)| (at, age)).collect();
        // Stable bytes for the same world, so a save with nothing
        // changed produces an identical file.
        carcasses.sort_by_key(|&(at, _)| at);
        let count = carcasses.len();
        let bytes = bincode::serialize(&SaveFile {
            version: SAVE_FORMAT_VERSION,
            carcasses,
        })
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        let tmp_path = final_path.with_extension("bin.tmp");
        std::fs::write(&tmp_path, &bytes)?;
        std::fs::rename(&tmp_path, &final_path)?;
        self.dirty = false;
        Ok(count)
    }

    /// Reads them back. A missing or unreadable file means every
    /// carcass in the world is a fresh one -- the fires' bargain, and
    /// for the fires' reason: losing this is a day's grace, and
    /// refusing to start is a world nobody can play.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let Ok(save) = bincode::deserialize::<SaveFile>(&bytes) else {
            return Ok(0);
        };
        if save.version != SAVE_FORMAT_VERSION {
            return Ok(0);
        }
        self.age.clear();
        for (at, age) in save.carcasses {
            // Clamped to the longest life anything in this map has, and
            // not to the carcass's: the file does not say which cells
            // are bodies (it never needed to -- the world does), so
            // clamping to five would have quietly handed every corpse
            // past its fifth step three free steps at every restart.
            self.age.insert(at, age.min(CORPSE_STEPS_TO_ROT));
        }
        self.dirty = false;
        Ok(self.age.len())
    }
}

#[cfg(test)]
#[path = "carrion_tests.rs"]
mod tests;
