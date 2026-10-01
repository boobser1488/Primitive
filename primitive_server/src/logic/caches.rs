//! What is buried where: the one list in the game that is never sent to
//! anybody.
//!
//! The rules -- what a hole is, what goes in one and over one, what smells
//! and what digs -- are in `primitive_shared::cache`, with the argument for
//! why a cache is not a block. This is the part only the authority has: the
//! list, the file it is kept in, and the three ways a buried bundle or pot
//! comes back out of the ground.
//!
//! ## Why a list beside the world, and its own file
//!
//! The chests' reasons (`logic::containers`): a cell is one `u16` and the
//! world stores nothing else, and a variable payload in the world's
//! overlay would make every chunk read pay for a handful of cells. **And
//! one reason of its own: the chests' store is read by everything that
//! opens a container**, which is a path a client can ask down -- the chest
//! screen, the rot pass's broadcasts to whoever has a chest open, the
//! vermin's raids. A buried pot kept there would be one forgotten check
//! away from being drawn on everybody's screen. Burying takes the holder's
//! contents *out* of that store and into this list; nothing that talks to a
//! client has a reference to it at all.
//!
//! `caches.bin` beside the world, on the walls' terms: a world saved before
//! caches has no such file, which reads as "nothing buried". **Version 1
//! held one stack a cache**, from before a cache was a bundle or a pot; it
//! is read as a bundle with that stack in its first square
//! ([`Buried::from_stack`]), so nothing anybody buried is lost to the change.
//!
//! ## How a cache comes back up
//!
//! **Into the hole, as the bundle or the pot it went down as**, with what is
//! in it, a container to be opened -- not a spray of stacks on the grass.
//! Three ways:
//!
//! * **Dug out** (`spawn_block_drop`, which every way a block becomes items
//!   goes through): the last slice of the earth.
//! * **The ground over it goes some other way** ([`Caches::exposed`]): the
//!   fill slides when the floor under it is dug out, water washes a bitten
//!   block away, a landslide takes the hillside.
//! * **An animal digs it** ([`Caches::sniff`]): the bundle comes back torn
//!   open with the food gone (see `cache` for when).
//!
//! **A tick later, not in the same breath** ([`Caches::opening`]). The dig
//! comes through the placement's break path, which writes the cell to air
//! and tells everybody so *after* it has spawned the drops -- a holder
//! written back inside the drop would be overwritten on every client by
//! that air while the server held a pot. So the cache is taken off the list
//! at once (nothing can dig it twice) and stood back in its hole on the
//! next tick, where nothing comes after it. If the cell is not empty by
//! then -- water ran into it, somebody built in it -- what was buried comes
//! up as items beside it rather than inside a block.
//!
//! A cell that changes from one solid thing to another -- dirt greening
//! into turf, sand settling onto it from above -- is still the ground over
//! the cache, and the cache stays buried. That is what "survives the grass
//! growing over it" is: nothing has to happen at all.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use primitive_shared::animals::Species;
use primitive_shared::cache::{self, DIG_CHANCE, SMELL_REACH, SNIFF_EVERY_SECONDS};
use primitive_shared::inventory::{Inventory, Stack};
use primitive_shared::types::BlockId;

use crate::logic::rng::Rng;
use crate::logic::world::World;

/// Where a cache is: the cell of the earth over it, in global blocks.
pub type CachePos = (i32, i32, i32);

/// Its own version, independent of the world's (`logic::containers`).
/// **2 is the holder**: a bundle or a pot and a store, where 1 was a stack.
const SAVE_FORMAT_VERSION: u32 = 2;

/// One cache under the earth: what it is buried in, and what is in that.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Buried {
    /// `cache::BLOCK_CACHE_BUNDLE` or `cache::BLOCK_CACHE_POT`, as it stood.
    pub holder: BlockId,
    /// Its squares, as the containers' store held them.
    pub contents: Inventory,
}

/// Two caches are the same when the same holder holds the same squares --
/// `Inventory` has no equality of its own to derive one from.
impl PartialEq for Buried {
    fn eq(&self, other: &Self) -> bool {
        self.holder == other.holder && self.contents.slots() == other.contents.slots()
    }
}

impl Buried {
    /// **A version-1 cache: one bare stack.** A bundle with that stack in its
    /// first square -- the cheaper holder, because nothing about a bare stack
    /// in the dirt kept it dry or kept its smell in.
    pub fn from_stack(stack: Stack) -> Buried {
        let mut contents = Inventory::chest();
        contents.put_in_slot(0, stack);
        Buried { holder: cache::BLOCK_CACHE_BUNDLE, contents }
    }
}

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    caches: Vec<(CachePos, Buried)>,
}

/// What a version-1 file was: one stack a cache. Read and never written.
#[derive(Deserialize)]
struct SaveFileV1 {
    #[allow(dead_code)]
    version: u32,
    caches: Vec<(CachePos, Stack)>,
}

/// What an animal did to a cache: the cell it opened, what was over it
/// (thrown out beside the hole), what it ate, and the torn bundle with what
/// it left -- which goes back into the open hole.
#[derive(Debug, Clone, PartialEq)]
pub struct DugUp {
    pub at: CachePos,
    pub fill: BlockId,
    pub eaten: Vec<Stack>,
    pub left: Buried,
    pub by: Species,
}

#[derive(Default)]
pub struct Caches {
    buried: HashMap<CachePos, Buried>,
    dirty: bool,
    since_sniff: f32,
    /// Caches off the list and waiting a tick to stand back in their hole.
    /// See the module note, "a tick later". **Saved with the buried ones**
    /// (`save`): a restart between the dig and the next tick reads it back
    /// as still buried, and the next spade finds it again.
    opening: Vec<(CachePos, Buried)>,
}

impl Caches {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.buried.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buried.is_empty() && self.opening.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// What is buried at `at`, for the server's own use and the tests'.
    /// **Never on any path that answers a client**: see the module note.
    pub fn at(&self, at: CachePos) -> Option<&Buried> {
        self.buried.get(&at)
    }

    /// Every cache, for the rot pass to walk.
    pub fn positions(&self) -> Vec<CachePos> {
        self.buried.keys().copied().collect()
    }

    /// Buries `cache` at `at`. Answers whatever was buried there already --
    /// which nothing a player does can make happen (a hole has to be empty
    /// to be filled), and which the caller lets up rather than deletes,
    /// because it was somebody's.
    pub fn bury(&mut self, at: CachePos, cache: Buried) -> Option<Buried> {
        self.dirty = true;
        self.buried.insert(at, cache)
    }

    /// Takes the cache out of the ground at `at`, if there is one, and puts
    /// it on the way back into its hole ([`Caches::take_opening`]). Answers
    /// whether there was one.
    pub fn unearth(&mut self, at: CachePos) -> bool {
        match self.buried.remove(&at) {
            Some(cache) => {
                self.opening.push((at, cache));
                self.dirty = true;
                true
            }
            None => false,
        }
    }

    /// The caches dug out since the last tick, to be stood in their holes.
    pub fn take_opening(&mut self) -> Vec<(CachePos, Buried)> {
        std::mem::take(&mut self.opening)
    }

    /// Rewrites what is in the cache at `at` in place: the rot clock's way in.
    /// Answers whether anything changed.
    pub fn edit(&mut self, at: CachePos, change: impl FnOnce(&mut Buried) -> bool) -> bool {
        let Some(cache) = self.buried.get_mut(&at) else {
            return false;
        };
        let changed = change(cache);
        self.dirty |= changed;
        changed
    }

    /// The caches whose ground has gone, put on the way back up: every one in
    /// a loaded chunk whose cell is no longer anything a cache lies buried
    /// in. A chunk nobody has loaded is left alone -- the world stands still
    /// where nobody is, as it does for every pass on this server.
    pub fn exposed(&mut self, world: &World) -> usize {
        let gone: Vec<CachePos> = self
            .buried
            .keys()
            .copied()
            .filter(|&at| world.cached_block(at.0, at.1, at.2).is_some_and(|block| !still_buried_under(block)))
            .collect();
        gone.into_iter().filter(|&at| self.unearth(at)).count()
    }

    /// One interval of the animals' noses. `diggers` is where the animals
    /// are; only those that dig for food (`cache::digs_for_food`) count.
    /// Answers the caches they opened, taken off the list. The caller writes
    /// the hole, throws the earth out, and stands what is left in it.
    ///
    /// Stepped by `dt` and acting every [`SNIFF_EVERY_SECONDS`], so the
    /// chance a check is the same at any tick rate.
    pub fn sniff(&mut self, dt: f32, world: &World, diggers: &[(Species, (f32, f32, f32))], rng: &mut Rng) -> Vec<DugUp> {
        self.since_sniff += dt.clamp(0.0, 1.0);
        if self.since_sniff < SNIFF_EVERY_SECONDS {
            return Vec::new();
        }
        self.since_sniff = 0.0;
        if diggers.is_empty() {
            return Vec::new();
        }
        let mut dug = Vec::new();
        let smelling: Vec<CachePos> = self
            .buried
            .iter()
            .filter(|(_, cache)| cache::cache_smells(cache.holder, &cache.contents))
            .map(|(&at, _)| at)
            .collect();
        for at in smelling {
            let Some(fill) = world.cached_block(at.0, at.1, at.2) else {
                continue;
            };
            if !cache::soft_fill(fill) {
                continue;
            }
            let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
            let near = diggers.iter().filter(|(species, _)| cache::digs_for_food(*species)).find(|(_, p)| {
                let (dx, dy, dz) = (p.0 - centre.0, p.1 - centre.1, p.2 - centre.2);
                dx * dx + dy * dy + dz * dz <= SMELL_REACH * SMELL_REACH
            });
            let Some(&(by, _)) = near else {
                continue;
            };
            if !rng.chance(DIG_CHANCE) {
                continue;
            }
            let Some(mut left) = self.buried.remove(&at) else {
                continue;
            };
            self.dirty = true;
            // **It eats what it smelt, and leaves the rest in the torn
            // hide**: the ingots under the meat are still there, which is
            // what makes the dig a loss to read rather than a theft.
            let mut eaten = Vec::new();
            for slot in 0..left.contents.slots().len() {
                if left.contents.slots()[slot].is_some_and(|stack| cache::smells(&stack)) {
                    eaten.extend(left.contents.take_slot(slot));
                }
            }
            dug.push(DugUp { at, fill, eaten, left, by });
        }
        dug
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("caches.bin")
    }

    /// Writes them out, atomically, the walls' way. **What is on its way
    /// back up is written as still buried**, so a crash in the tick between
    /// the dig and the hole loses nothing.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut caches: Vec<(CachePos, Buried)> = self
            .buried
            .iter()
            .map(|(&at, cache)| (at, cache.clone()))
            .chain(self.opening.iter().cloned())
            .collect();
        caches.sort_by_key(|(at, _)| *at);
        let count = caches.len();
        let bytes = bincode::serialize(&SaveFile { version: SAVE_FORMAT_VERSION, caches })
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        let tmp_path = final_path.with_extension("bin.tmp");
        std::fs::write(&tmp_path, &bytes)?;
        std::fs::rename(&tmp_path, &final_path)?;
        self.dirty = false;
        Ok(count)
    }

    /// Reads them back. A missing file is a world from before caches; a
    /// version-1 file is a world of one-stack caches, each read as a bundle.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let invalid = |e: bincode::Error| std::io::Error::new(std::io::ErrorKind::InvalidData, e);
        // The version is the file's first field in both shapes, so it can be
        // read alone before either is chosen.
        let version: u32 = bincode::deserialize(&bytes).map_err(invalid)?;
        let caches: Vec<(CachePos, Buried)> = match version {
            1 => {
                let old: SaveFileV1 = bincode::deserialize(&bytes).map_err(invalid)?;
                old.caches.into_iter().map(|(at, stack)| (at, Buried::from_stack(stack))).collect()
            }
            SAVE_FORMAT_VERSION => bincode::deserialize::<SaveFile>(&bytes).map_err(invalid)?.caches,
            other => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("caches.bin is version {other}, this build reads up to {SAVE_FORMAT_VERSION}"),
                ))
            }
        };
        self.buried.clear();
        self.opening.clear();
        for (at, mut cache) in caches {
            // **Through the pack's own repair**, as a chest's slots are: a
            // stack off disk is a stack a build that knew less wrote.
            cache.contents.sanitize();
            if !cache::is_holder(cache.holder) {
                cache.holder = cache::BLOCK_CACHE_BUNDLE;
            }
            self.buried.insert(at, cache);
        }
        self.dirty = version != SAVE_FORMAT_VERSION;
        Ok(self.buried.len())
    }
}

/// Is this cell still the ground over a cache? **Anything solid**: earth,
/// the turf that greened over it, sand that settled onto it, a bite taken
/// out of it by somebody who stopped before the last slice. What lets a
/// cache out is the cell opening -- air, water, a plant in the gap.
pub fn still_buried_under(block: BlockId) -> bool {
    primitive_shared::types::is_collidable(block) && !primitive_shared::types::is_liquid(block)
}

// ---- on the server: the gestures and the tick ----

/// Is `block` put into the cell at `at` a burial: the cell holds a bundle
/// or a pot standing in a hole, and `block` is earth or rock
/// (`cache::fills`)? Asked by the placement before it asks anything else of
/// the cell, because the cell is not empty and the ordinary placement would
/// refuse it.
pub(crate) fn buries_here(ctx: &std::sync::Arc<crate::Context>, at: CachePos, block: BlockId) -> bool {
    cache::fills(block)
        && ctx.world.cached_block(at.0, at.1, at.2).is_some_and(cache::is_holder)
        && cache::is_hole(|x, y, z| ctx.world.cached_block(x, y, z), at)
}

/// The earth in the hand put over the bundle or pot in the hole at `at`.
///
/// **What the player is told is what anybody watching is told: the cell is
/// earth now.** The block goes out to everybody as any placement does; the
/// holder and what is in it go into the list and nowhere else -- out of the
/// containers' store, so no screen, no rot broadcast and no raid can find
/// them. Everything is checked before anything is spent: the hand has to
/// hold what was asked for, and the hole has to still be one.
pub(crate) fn bury_from_hand(
    ctx: &std::sync::Arc<crate::Context>,
    handle: &std::sync::Arc<crate::net::players::PlayerHandle>,
    at: CachePos,
    asked: BlockId,
) {
    use primitive_shared::types::{block_kind, placed};
    let (feet, slot, held, yaw, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        (state.position, slot, state.inventory.slots().get(slot).copied().flatten(), state.yaw, state.vitals.is_dead())
    };
    if dead {
        return;
    }
    let Some(held) = held.filter(|stack| block_kind(stack.block) == block_kind(asked) && cache::fills(stack.block)) else {
        return;
    };
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
        None,
    ) || !buries_here(ctx, at, held.block)
    {
        return;
    }
    let Some(holder) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    let fill = placed(held.block, yaw, (0, 1, 0));
    // Spent first, under the lock that read it, so two clicks cannot bury
    // with one clod.
    let spent = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let still = state.inventory.slots().get(slot).copied().flatten();
        let taken = still == Some(held) && state.selected_slot == slot && state.inventory.take_from(slot, 1) == 1;
        if taken {
            state.inventory_dirty = true;
        }
        taken
    };
    if !spent {
        return;
    }
    crate::close_chest_for_everyone(ctx, at);
    if !ctx.world.set_block(at.0, at.1, at.2, fill) {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory.add_worn(held.block, 1, held.damage);
        state.inventory_dirty = true;
        drop(state);
        crate::send_inventory(handle);
        return;
    }
    let contents = ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).take(at).unwrap_or_else(Inventory::chest);
    let orphan = ctx.caches.lock().unwrap_or_else(|e| e.into_inner()).bury(at, Buried { holder: block_kind(holder), contents });
    if let Some(orphan) = orphan {
        let over = (f64::from(at.0) + 0.5, f64::from(at.1) + 1.2, f64::from(at.2) + 0.5);
        spill(ctx, &orphan, over);
    }
    ctx.metrics.block_edits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_edit = Some(std::time::Instant::now());
        state.gesture.made(primitive_shared::protocol::Action::Place);
    }
    ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
    crate::notify_mechanics(ctx, at.0, at.1, at.2);
    crate::broadcast_block(ctx, at, fill);
    let left = handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(slot);
    crate::held_slot_changed(ctx, handle.id, slot, left);
    crate::send_inventory(handle);
}

/// The cell at `at` has just been dug out, or broken by anything that
/// drops what it broke: whatever was buried there is on its way back into
/// the hole, on the next tick (see the module note).
pub(crate) fn unearth_at(ctx: &std::sync::Arc<crate::Context>, at: CachePos) {
    ctx.caches.lock().unwrap_or_else(|e| e.into_inner()).unearth(at);
}

/// Everything in a cache and the holder itself, as items at `at`: what comes
/// up when there is no empty hole left for it to stand in.
fn spill(ctx: &std::sync::Arc<crate::Context>, cache: &Buried, at: (f64, f64, f64)) {
    let now = std::time::Instant::now();
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for stack in cache.contents.slots().iter().flatten() {
        items.spawn_worn(stack.block, stack.count, stack.damage, at, (0.0, 0.0, 0.0), None, now);
    }
    items.spawn(cache.holder, 1, at, (0.0, 0.0, 0.0), None, now);
}

/// Stands a cache back in its hole: the holder in the cell, what was in it
/// in the containers' store, and everybody told the cell. Into an empty
/// cell only; anything else and it comes up as items. Answers `false` for a
/// cell nobody has loaded, which waits.
fn stand_in_its_hole(ctx: &std::sync::Arc<crate::Context>, at: CachePos, cache: &Buried) -> bool {
    let Some(here) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return false;
    };
    let centre = (f64::from(at.0) + 0.5, f64::from(at.1) + 0.5, f64::from(at.2) + 0.5);
    if !primitive_shared::types::is_air(here) || !ctx.world.set_block(at.0, at.1, at.2, cache.holder) {
        spill(ctx, cache, centre);
        return true;
    }
    // Whatever a store at this cell still held is somebody's: let up beside
    // it, and never read as this cache's.
    let orphan = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        let orphan = chests.take(at);
        chests.edit(at, |store| {
            for (slot, stack) in cache.contents.slots().iter().enumerate() {
                if let Some(stack) = stack {
                    store.put_in_slot(slot, *stack);
                }
            }
        });
        orphan
    };
    if let Some(orphan) = orphan {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for stack in orphan.slots().iter().flatten() {
            items.spawn_worn(stack.block, stack.count, stack.damage, centre, (0.0, 0.0, 0.0), None, std::time::Instant::now());
        }
    }
    ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
    crate::notify_mechanics(ctx, at.0, at.1, at.2);
    crate::broadcast_block(ctx, at, cache.holder);
    true
}

/// Once a tick: the caches dug out since the last stood back in their
/// holes, the ones whose ground went some other way after them, and the
/// animals' noses asked (`Caches::sniff`). An animal's dig opens the cell,
/// throws the earth out beside it and leaves the torn bundle in the hole.
pub(crate) fn tick(ctx: &std::sync::Arc<crate::Context>, dt: f32, rng: &mut Rng) {
    let (opening, due) = {
        let mut caches = ctx.caches.lock().unwrap_or_else(|e| e.into_inner());
        if caches.is_empty() {
            return;
        }
        caches.exposed(&ctx.world);
        caches.since_sniff += dt.clamp(0.0, 1.0);
        (caches.take_opening(), caches.since_sniff >= SNIFF_EVERY_SECONDS)
    };
    let waiting: Vec<(CachePos, Buried)> =
        opening.into_iter().filter(|(at, cache)| !stand_in_its_hole(ctx, *at, cache)).collect();
    if !waiting.is_empty() {
        let mut caches = ctx.caches.lock().unwrap_or_else(|e| e.into_inner());
        caches.opening.extend(waiting);
    }
    if !due {
        return;
    }
    // Where every animal that digs is, read with the animals' lock alone and
    // let go before the caches' is taken.
    let diggers: Vec<(Species, (f32, f32, f32))> = {
        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        [Species::Bear, Species::Boar, Species::Fox]
            .into_iter()
            .filter(|&species| cache::digs_for_food(species))
            .flat_map(|species| animals.positions_of(species).into_iter().map(move |at| (species, at)))
            .collect()
    };
    // `sniff` keeps its own interval and it is due, so it acts now.
    let dug = ctx.caches.lock().unwrap_or_else(|e| e.into_inner()).sniff(0.0, &ctx.world, &diggers, rng);
    for hole in dug {
        let at = hole.at;
        if !ctx.world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_AIR) {
            ctx.caches.lock().unwrap_or_else(|e| e.into_inner()).bury(at, hole.left);
            continue;
        }
        // **The earth thrown out beside the hole**: the one thing a player
        // coming back needs to see to know what happened here.
        if let Some(earth) = primitive_shared::types::block_drop(hole.fill) {
            let beside = (f64::from(at.0) + 0.5, f64::from(at.1) + 1.2, f64::from(at.2) + 0.5);
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(earth, 1, beside, (0.6, 0.4, 0.0), None, std::time::Instant::now());
        }
        stand_in_its_hole(ctx, at, &hole.left);
        if ctx.options.logging {
            println!("[caches] a {} dug up a cache at {at:?}", hole.by.name());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitive_shared::cache::{BLOCK_CACHE_BUNDLE, BLOCK_CACHE_POT};
    use primitive_shared::types::{BLOCK_AIR, BLOCK_COPPER_INGOT, BLOCK_DIRT, BLOCK_GRASS, BLOCK_RAW_MEAT, BLOCK_STONE};
    use std::sync::Arc;

    const AT: CachePos = (4, primitive_shared::showcase::GROUND_Y, 6);

    /// One sniff, due now: the interval is the tick's business, the noses
    /// are what is being tested.
    fn sniff_now(caches: &mut Caches, world: &World, diggers: &[(Species, (f32, f32, f32))], rng: &mut Rng) -> Vec<DugUp> {
        caches.since_sniff = SNIFF_EVERY_SECONDS;
        caches.sniff(0.0, world, diggers, rng)
    }

    fn a_world_with_dirt_at(at: CachePos, block: BlockId) -> Arc<World> {
        let world = Arc::new(World::with_preset(7, primitive_shared::worldgen::Preset::Test, 64));
        let pos = primitive_shared::types::ChunkPos::from_global(at.0, at.2).0;
        world.insert(world.generate(pos));
        world.set_block(at.0, at.1, at.2, block);
        world
    }

    /// A holder with these stacks in its first squares.
    fn holding(holder: BlockId, stacks: &[Stack]) -> Buried {
        let mut contents = Inventory::chest();
        for (slot, stack) in stacks.iter().enumerate() {
            contents.put_in_slot(slot, *stack);
        }
        Buried { holder, contents }
    }

    #[test]
    fn a_cache_survives_the_grass_growing_over_it_and_comes_up_when_the_ground_goes() {
        let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
        let mut caches = Caches::new();
        let pot = holding(BLOCK_CACHE_POT, &[Stack::new(BLOCK_COPPER_INGOT, 12)]);
        caches.bury(AT, pot.clone());
        assert_eq!(caches.exposed(&world), 0, "a cache under plain dirt was let out");
        world.set_block(AT.0, AT.1, AT.2, BLOCK_GRASS);
        assert_eq!(caches.exposed(&world), 0, "the turf greening over a cache let it out");
        world.set_block(AT.0, AT.1, AT.2, BLOCK_AIR);
        assert_eq!(caches.exposed(&world), 1);
        assert!(caches.at(AT).is_none(), "an exposed cache is still listed as buried");
        assert_eq!(caches.take_opening(), vec![(AT, pot)], "the exposed cache did not come up whole");
    }

    #[test]
    fn a_cache_survives_a_save_and_a_restart_and_so_does_one_on_its_way_up() {
        let dir = std::env::temp_dir().join(format!("primitive-caches-{}-{:?}", std::process::id(), std::thread::current().id()));
        let mut caches = Caches::new();
        let jug = primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_GRAIN, 9);
        let pot = holding(BLOCK_CACHE_POT, &[jug, Stack::new(BLOCK_COPPER_INGOT, 5)]);
        caches.bury(AT, pot.clone());
        let bundle = holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_COPPER_INGOT, 3)]);
        caches.bury((1, 2, 3), bundle.clone());
        // Dug, and the server stops before the tick that stands it up.
        assert!(caches.unearth((1, 2, 3)));
        caches.save(&dir).unwrap();
        let mut back = Caches::new();
        assert_eq!(back.load(&dir).unwrap(), 2);
        assert_eq!(back.at(AT), Some(&pot), "the pot and the grain in its jug did not survive the restart");
        assert_eq!(back.at((1, 2, 3)), Some(&bundle), "a cache dug in the last tick before a crash was lost");
        assert!(!back.is_dirty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_one_stack_cache_from_the_first_format_comes_back_as_a_bundle_holding_it() {
        let dir = std::env::temp_dir().join(format!("primitive-caches-v1-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The first build's file exactly: a version and a list of stacks.
        #[derive(Serialize)]
        struct V1 {
            version: u32,
            caches: Vec<(CachePos, Stack)>,
        }
        let bytes = bincode::serialize(&V1 { version: 1, caches: vec![(AT, Stack::new(BLOCK_COPPER_INGOT, 12))] }).unwrap();
        std::fs::write(dir.join("caches.bin"), bytes).unwrap();
        let mut caches = Caches::new();
        assert_eq!(caches.load(&dir).unwrap(), 1, "an old cache file did not open");
        let back = caches.at(AT).expect("the old cache was lost");
        assert_eq!(back.holder, BLOCK_CACHE_BUNDLE);
        assert_eq!(back.contents.slots()[0], Some(Stack::new(BLOCK_COPPER_INGOT, 12)), "the stack did not land in the first square");
        assert_eq!(back.contents.total_items(), 12, "the old cache gained or lost something");
        assert!(caches.is_dirty(), "an old file read is not written back in the new shape");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_boar_tears_open_a_bundle_of_meat_under_earth_and_never_a_pot_ingots_or_meat_under_stone() {
        let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
        let beside = (AT.0 as f32 + 2.0, AT.1 as f32 + 1.0, AT.2 as f32);
        let mut rng = Rng::seeded(5);
        let mut caches = Caches::new();
        let never = |caches: &mut Caches, rng: &mut Rng, species: Species, what: &str| {
            for _ in 0..200 {
                assert!(sniff_now(caches, &world, &[(species, beside)], rng).is_empty(), "{what}");
            }
        };
        caches.bury(AT, holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_COPPER_INGOT, 3)]));
        never(&mut caches, &mut rng, Species::Boar, "a boar dug up a bundle of ingots");
        caches.bury(AT, holding(BLOCK_CACHE_POT, &[Stack::new(BLOCK_RAW_MEAT, 3)]));
        never(&mut caches, &mut rng, Species::Boar, "a boar smelt meat through a pot's lid");
        world.set_block(AT.0, AT.1, AT.2, BLOCK_STONE);
        caches.bury(AT, holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_RAW_MEAT, 3)]));
        never(&mut caches, &mut rng, Species::Boar, "a boar dug through stone");
        world.set_block(AT.0, AT.1, AT.2, BLOCK_DIRT);
        never(&mut caches, &mut rng, Species::Deer, "a deer dug a cache");
        // ...and a boar does, within a handful of sniffs, and leaves the
        // ingots that were under the meat.
        caches.bury(AT, holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_RAW_MEAT, 3), Stack::new(BLOCK_COPPER_INGOT, 2)]));
        let dug = (0..60)
            .flat_map(|_| sniff_now(&mut caches, &world, &[(Species::Boar, beside)], &mut rng))
            .next()
            .expect("a boar beside a bundle of meat under earth never dug it");
        assert_eq!(dug.at, AT);
        assert_eq!(dug.fill, BLOCK_DIRT);
        assert_eq!(dug.eaten, vec![Stack::new(BLOCK_RAW_MEAT, 3)]);
        assert_eq!(dug.left.contents.count(BLOCK_COPPER_INGOT), 2, "the boar took the ingots with the meat");
        assert_eq!(dug.left.holder, BLOCK_CACHE_BUNDLE);
        assert!(caches.at(AT).is_none());
    }

    #[test]
    fn nothing_far_off_smells_a_cache() {
        let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
        let far = (AT.0 as f32 + SMELL_REACH + 3.0, AT.1 as f32, AT.2 as f32);
        let mut rng = Rng::seeded(9);
        let mut caches = Caches::new();
        caches.bury(AT, holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_RAW_MEAT, 3)]));
        for _ in 0..300 {
            assert!(sniff_now(&mut caches, &world, &[(Species::Bear, far)], &mut rng).is_empty());
        }
    }

    // ---- through the server: a player's gestures, a real world, a save ----

    use crate::butchering_tests::{a_hunter, hold, FLOOR};
    use primitive_shared::types::BLOCK_SAND;

    /// A hole a stride from where the hunter stands: stone under it and on
    /// all four sides, air in it.
    const HOLE: CachePos = (1, FLOOR + 1, 1);

    fn a_hole(ctx: &std::sync::Arc<crate::Context>) {
        for (dx, dy, dz) in [(0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
            assert!(ctx.world.set_block(HOLE.0 + dx, HOLE.1 + dy, HOLE.2 + dz, BLOCK_STONE));
        }
        assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, BLOCK_AIR));
        assert!(cache::is_hole(|x, y, z| ctx.world.cached_block(x, y, z), HOLE));
    }

    /// Stands `holder` in the hole with `stacks` in it, and puts `fill`
    /// over it by the burying gesture.
    fn bury(
        ctx: &std::sync::Arc<crate::Context>,
        handle: &std::sync::Arc<crate::net::players::PlayerHandle>,
        holder: BlockId,
        stacks: &[Stack],
        fill: BlockId,
    ) {
        assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, holder));
        ctx.chests.lock().unwrap().edit(HOLE, |store| {
            for (slot, stack) in stacks.iter().enumerate() {
                store.put_in_slot(slot, *stack);
            }
        });
        hold(handle, Some(Stack::new(fill, 4)));
        assert!(buries_here(ctx, HOLE, fill), "earth over a bundle in a hole is not a burial");
        bury_from_hand(ctx, handle, HOLE, fill);
    }

    #[test]
    fn earth_over_a_pot_in_a_hole_leaves_nothing_but_earth_and_nothing_a_client_can_read() {
        let (ctx, handle, _rx) = a_hunter();
        a_hole(&ctx);
        let stacks = [Stack::new(BLOCK_COPPER_INGOT, 12), Stack::new(BLOCK_RAW_MEAT, 4)];
        bury(&ctx, &handle, BLOCK_CACHE_POT, &stacks, BLOCK_DIRT);
        assert_eq!(ctx.world.cached_block(HOLE.0, HOLE.1, HOLE.2), Some(BLOCK_DIRT), "the hole is not plain earth");
        // **Nothing any client is sent about this cell knows it is a cache**:
        // no container behind it, nothing in the store every container screen
        // and every rot broadcast reads, nothing a set-down message names.
        assert!(crate::set_down_item_message(&ctx, HOLE).is_none());
        assert!(ctx.chests.lock().unwrap().contents(HOLE).is_empty(), "the pot's contents stayed where a chest screen could read them");
        assert!(!primitive_shared::types::is_container(BLOCK_DIRT));
        let buried = ctx.caches.lock().unwrap().at(HOLE).cloned().expect("nothing was buried");
        assert_eq!(buried.holder, BLOCK_CACHE_POT);
        assert_eq!(buried.contents.count(BLOCK_COPPER_INGOT), 12);
        assert_eq!(buried.contents.count(BLOCK_RAW_MEAT), 4);
        assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_DIRT), 3, "the earth was not spent");
    }

    #[test]
    fn digging_the_cell_out_stands_the_bundle_back_in_its_hole_with_everything_in_it() {
        let (ctx, handle, _rx) = a_hunter();
        a_hole(&ctx);
        let stacks = [Stack::new(BLOCK_COPPER_INGOT, 7), Stack::new(BLOCK_STONE, 9), Stack::new(BLOCK_RAW_MEAT, 1)];
        bury(&ctx, &handle, BLOCK_CACHE_BUNDLE, &stacks, BLOCK_SAND);
        // Every way a cell breaks into items comes through here, the spade's
        // last slice among them -- and the break path tells everybody "air"
        // after it, so the bundle comes back on the tick that follows.
        assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, BLOCK_AIR));
        crate::spawn_block_drop(&ctx, BLOCK_SAND, HOLE);
        assert!(ctx.caches.lock().unwrap().at(HOLE).is_none(), "a dug cache can be dug twice");
        let mut rng = Rng::seeded(1);
        tick(&ctx, 0.05, &mut rng);
        assert_eq!(ctx.world.cached_block(HOLE.0, HOLE.1, HOLE.2), Some(BLOCK_CACHE_BUNDLE), "the bundle is not back in the hole");
        let store = ctx.chests.lock().unwrap().contents(HOLE);
        assert_eq!(store.count(BLOCK_COPPER_INGOT), 7);
        assert_eq!(store.count(BLOCK_STONE), 9);
        assert_eq!(store.count(BLOCK_RAW_MEAT), 1);
        assert!(ctx.caches.lock().unwrap().is_empty(), "the cache is still listed after it was dug up");
    }

    #[test]
    fn a_bundle_is_three_squares_and_a_pot_six_and_neither_takes_a_square_more() {
        let (ctx, _handle, _rx) = a_hunter();
        a_hole(&ctx);
        for (holder, slots) in [(BLOCK_CACHE_BUNDLE, 3usize), (BLOCK_CACHE_POT, 6usize)] {
            assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, holder));
            let roles = crate::roles_at(&ctx, HOLE);
            for slot in 0..slots {
                assert!(roles.accepts(slot, BLOCK_COPPER_INGOT), "{holder} refused its square {slot}");
            }
            assert!(!roles.accepts(slots, BLOCK_COPPER_INGOT), "{holder} took a square past its {slots}");
        }
    }

    #[test]
    fn a_cache_is_still_there_after_the_server_is_saved_and_started_again() {
        let dir = std::env::temp_dir().join(format!("primitive-cache-restart-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&dir);
        let settings = || crate::settings::ServerSettings {
            bind_addr: "127.0.0.1:0".to_string(),
            world_dir: dir.display().to_string(),
            plugin_dir: String::new(),
            ..Default::default()
        };
        let pot = holding(BLOCK_CACHE_POT, &[Stack::new(BLOCK_COPPER_INGOT, 3)]);
        {
            let ctx = crate::test_context(settings(), crate::RunOptions::embedded());
            let pos = primitive_shared::types::ChunkPos::from_global(HOLE.0, HOLE.2).0;
            ctx.world.insert(ctx.world.generate(pos));
            ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, BLOCK_DIRT);
            ctx.caches.lock().unwrap().bury(HOLE, pot.clone());
            crate::run_command(&ctx, "/save", crate::logic::commands::Permission::Operator, None);
            assert!(dir.join("caches.bin").exists(), "the save did not write the caches");
        }
        let ctx = crate::test_context(settings(), crate::RunOptions::embedded());
        assert_eq!(ctx.caches.lock().unwrap().at(HOLE), Some(&pot), "the cache did not come back with the world");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn earth_put_on_an_open_hole_with_nothing_in_it_is_only_earth() {
        let (ctx, _handle, _rx) = a_hunter();
        a_hole(&ctx);
        assert!(!buries_here(&ctx, HOLE, BLOCK_DIRT), "an empty hole was taken for a cache");
        assert!(ctx.caches.lock().unwrap().is_empty());
    }
}
