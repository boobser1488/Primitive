//! What is buried where: the one list in the game that is never sent to
//! anybody.
//!
//! The rules -- what a hole is, what fills one, what smells and what digs
//! -- are in `primitive_shared::cache`, with the argument for why a cache
//! is not a block. This is the part only the authority has: the list, the
//! file it is kept in, and the three ways a stack comes back out of the
//! ground.
//!
//! ## Why a list beside the world, and its own file
//!
//! The chests' reasons (`logic::containers`): a cell is one `u16` and the
//! world stores nothing else, and a variable payload in the world's
//! overlay would make every chunk read pay for a handful of cells. **And
//! one reason of its own: the chests' store is read by everything that
//! opens a container**, which is a path a client can ask down -- the chest
//! screen, the set-down's message (`ServerMessage::SetDownItem`), the
//! rot pass's broadcasts to whoever has a chest open. A cache kept there
//! would be one forgotten `is_set_down` check away from being drawn on
//! everybody's screen. Kept here, nothing that talks to a client has a
//! reference to it at all: the only ways out of this list are a hand
//! digging the cell, the ground over it going, and an animal.
//!
//! `caches.bin` beside the world, on the walls' terms: a world saved
//! before caches has no such file, which reads as "nothing buried".
//!
//! ## How a stack comes back up
//!
//! * **Dug out** (`spawn_block_drop` on the server, which every way a
//!   block becomes an item goes through): the stack falls out with the
//!   last slice, at the cell, for whoever is standing there.
//! * **The ground over it goes some other way** ([`Caches::exposed`]): the
//!   fill slides when the floor under it is dug out, water washes a
//!   bitten block away, a landslide takes the hillside. A sweep over the
//!   list a second finds the cells that are no longer anything a stack can
//!   be buried in and drops the stack where it lay. Without it, a cache
//!   whose earth fell away would be a stack lying in the open that nobody
//!   could see or pick up -- the list's one way to lose something.
//! * **An animal digs it** ([`Caches::sniff`]): see `cache` for when.
//!
//! A cell that changes from one solid thing to another -- dirt greening
//! into turf, sand settling onto it from above -- is still the ground over
//! the stack, and the stack stays buried. That is what "survives the grass
//! growing over it" is: nothing has to happen at all.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use primitive_shared::animals::Species;
use primitive_shared::cache::{self, DIG_CHANCE, SMELL_REACH, SNIFF_EVERY_SECONDS};
use primitive_shared::inventory::Stack;
use primitive_shared::types::BlockId;

use crate::logic::rng::Rng;
use crate::logic::world::World;

/// Where a cache is: the cell of the earth over it, in global blocks.
pub type CachePos = (i32, i32, i32);

/// Its own version, independent of the world's (`logic::containers`).
const SAVE_FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct SaveFile {
    version: u32,
    caches: Vec<(CachePos, Stack)>,
}

/// What an animal did to a cache: the cell it opened, what was over it
/// (thrown out beside the hole), and what it found -- which it ate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DugUp {
    pub at: CachePos,
    pub fill: BlockId,
    pub eaten: Stack,
    pub by: Species,
}

#[derive(Default)]
pub struct Caches {
    buried: HashMap<CachePos, Stack>,
    dirty: bool,
    since_sniff: f32,
}

impl Caches {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.buried.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buried.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// What is buried at `at`, for the server's own use and the tests'.
    /// **Never on any path that answers a client**: see the module note.
    pub fn at(&self, at: CachePos) -> Option<Stack> {
        self.buried.get(&at).copied()
    }

    /// Every cache, for the rot pass to walk.
    pub fn positions(&self) -> Vec<CachePos> {
        self.buried.keys().copied().collect()
    }

    /// Buries `stack` at `at`. Answers whatever was buried there already --
    /// which nothing a player does can make happen (a hole has to be empty
    /// to be filled), and which the caller drops rather than deletes,
    /// because it was somebody's.
    pub fn bury(&mut self, at: CachePos, stack: Stack) -> Option<Stack> {
        self.dirty = true;
        self.buried.insert(at, stack)
    }

    /// Takes the stack out of the ground at `at`, if there is one.
    pub fn unearth(&mut self, at: CachePos) -> Option<Stack> {
        let stack = self.buried.remove(&at);
        self.dirty |= stack.is_some();
        stack
    }

    /// Rewrites the stack at `at` in place: the rot clock's way in.
    pub fn edit(&mut self, at: CachePos, change: impl FnOnce(Stack) -> Option<Stack>) -> bool {
        let Some(stack) = self.buried.get(&at).copied() else {
            return false;
        };
        match change(stack) {
            Some(next) if next != stack => {
                self.buried.insert(at, next);
                self.dirty = true;
                true
            }
            _ => false,
        }
    }

    /// The caches whose ground has gone, taken off the list: every one in
    /// a loaded chunk whose cell is no longer anything a stack lies buried
    /// in. A chunk nobody has loaded is left alone -- the world stands
    /// still where nobody is, as it does for every pass on this server.
    pub fn exposed(&mut self, world: &World) -> Vec<(CachePos, Stack)> {
        let gone: Vec<CachePos> = self
            .buried
            .keys()
            .copied()
            .filter(|&at| world.cached_block(at.0, at.1, at.2).is_some_and(|block| !still_buried_under(block)))
            .collect();
        gone.into_iter().filter_map(|at| Some((at, self.unearth(at)?))).collect()
    }

    /// One interval of the animals' noses. `diggers` is where the animals
    /// are; only those that dig for food (`cache::digs_for_food`) count.
    /// Answers the caches
    /// they opened, taken off the list. The caller writes the hole, throws
    /// the earth out and tells everybody.
    ///
    /// Stepped by `dt` and acting every [`SNIFF_EVERY_SECONDS`], so the
    /// chance a check is the same at any tick rate.
    pub fn sniff(&mut self, dt: f32, world: &World, diggers: &[(Species, (f32, f32, f32))], rng: &mut Rng) -> Vec<DugUp> {
        self.since_sniff += dt.clamp(0.0, 1.0);
        if self.since_sniff < SNIFF_EVERY_SECONDS {
            return Vec::new();
        }
        if diggers.is_empty() {
            self.since_sniff = 0.0;
            return Vec::new();
        }
        self.since_sniff = 0.0;
        let mut dug = Vec::new();
        let smelling: Vec<CachePos> = self
            .buried
            .iter()
            .filter(|(_, stack)| cache::smells(stack.block, stack.damage))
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
            if let Some(eaten) = self.unearth(at) {
                dug.push(DugUp { at, fill, eaten, by });
            }
        }
        dug
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("caches.bin")
    }

    /// Writes them out, atomically, the walls' way.
    pub fn save(&mut self, dir: &Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let mut caches: Vec<(CachePos, Stack)> = self.buried.iter().map(|(&at, &stack)| (at, stack)).collect();
        caches.sort_by_key(|&(at, _)| at);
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

    /// Reads them back. A missing file is a world from before caches.
    pub fn load(&mut self, dir: &Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let save: SaveFile =
            bincode::deserialize(&bytes).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        if save.version != SAVE_FORMAT_VERSION {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("caches.bin is version {}, this build reads {SAVE_FORMAT_VERSION}", save.version),
            ));
        }
        self.buried.clear();
        for (at, stack) in save.caches {
            // **Through the pack's own repair**, as a chest's slots are: a
            // stack off disk is a stack a build that knew less wrote.
            let mut one = primitive_shared::inventory::Inventory::new();
            one.put_in_slot(0, stack);
            one.sanitize();
            if let Some(stack) = one.slots().first().copied().flatten() {
                self.buried.insert(at, stack);
            }
        }
        self.dirty = false;
        Ok(self.buried.len())
    }
}

/// Is this cell still the ground over a cache? **Anything solid**: earth,
/// the turf that greened over it, sand that settled onto it, a bite taken
/// out of it by somebody who stopped before the last slice. What lets a
/// stack out is the cell opening -- air, water, a plant in the gap.
pub fn still_buried_under(block: BlockId) -> bool {
    primitive_shared::types::is_collidable(block) && !primitive_shared::types::is_liquid(block)
}

// ---- on the server: the gestures and the tick ----

/// Is `block` put into the cell at `at` a burial: the cell holds a stack
/// laid in a hole, and `block` is earth or rock (`cache::fills`)? Asked by
/// the placement before it asks anything else of the cell, because the cell
/// is not empty and the ordinary placement would refuse it.
pub(crate) fn buries_here(ctx: &std::sync::Arc<crate::Context>, at: CachePos, block: BlockId) -> bool {
    use primitive_shared::types::is_set_down;
    cache::fills(block)
        && ctx.world.cached_block(at.0, at.1, at.2).is_some_and(is_set_down)
        && cache::is_hole(|x, y, z| ctx.world.cached_block(x, y, z), at)
}

/// The earth in the hand put over the stack laid in the hole at `at`.
///
/// **What the player is told is what anybody watching is told: the cell is
/// earth now.** The block goes out to everybody as any placement does,
/// and the stack goes into the list and nowhere else -- no message names
/// it, and nothing a client is ever sent about this cell again says there
/// is anything in it. Everything is checked before anything is spent: the
/// hand has to hold what was asked for, and the hole has to still be one.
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
    // The laid stack comes out of the containers' store -- where every path
    // a client can ask down could reach it -- and into the list, where none
    // can. A store that somehow held more than the one stack lets the rest
    // up beside the hole rather than burying a second slot nobody laid.
    let stored = ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).take(at);
    let mut laid = stored.iter().flat_map(|store| store.slots().iter().flatten().copied()).collect::<Vec<_>>().into_iter();
    let orphan = laid.next().and_then(|stack| ctx.caches.lock().unwrap_or_else(|e| e.into_inner()).bury(at, stack));
    {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        let over = (f64::from(at.0) + 0.5, f64::from(at.1) + 1.2, f64::from(at.2) + 0.5);
        for stack in laid.chain(orphan) {
            items.spawn_worn(stack.block, stack.count, stack.damage, over, (0.0, 0.0, 0.0), None, std::time::Instant::now());
        }
    }
    // A sod of peat that was laid there is not drying any more.
    ctx.peat.lock().unwrap_or_else(|e| e.into_inner()).lay(at, fill);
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
/// drops what it broke: whatever was buried there comes up with it, in
/// the hole, for whoever is standing there to pick up.
pub(crate) fn unearth_at(ctx: &std::sync::Arc<crate::Context>, at: CachePos) {
    let Some(stack) = ctx.caches.lock().unwrap_or_else(|e| e.into_inner()).unearth(at) else {
        return;
    };
    let centre = (f64::from(at.0) + 0.5, f64::from(at.1) + 0.5, f64::from(at.2) + 0.5);
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn_worn(
        stack.block,
        stack.count,
        stack.damage,
        centre,
        (0.0, 0.0, 0.0),
        None,
        std::time::Instant::now(),
    );
}

/// Once a tick: the caches whose ground went some other way are let out
/// where they lay, and the animals' noses are asked (`Caches::sniff`). An
/// animal's dig opens the cell, throws the earth out beside it and eats
/// what it found.
pub(crate) fn tick(ctx: &std::sync::Arc<crate::Context>, dt: f32, rng: &mut Rng) {
    let (exposed, due) = {
        let mut caches = ctx.caches.lock().unwrap_or_else(|e| e.into_inner());
        if caches.is_empty() {
            return;
        }
        let exposed = caches.exposed(&ctx.world);
        caches.since_sniff += dt.clamp(0.0, 1.0);
        (exposed, caches.since_sniff >= SNIFF_EVERY_SECONDS)
    };
    if !exposed.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for (at, stack) in exposed {
            let centre = (f64::from(at.0) + 0.5, f64::from(at.1) + 0.5, f64::from(at.2) + 0.5);
            items.spawn_worn(stack.block, stack.count, stack.damage, centre, (0.0, 0.0, 0.0), None, std::time::Instant::now());
        }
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
            continue;
        }
        // **The earth thrown out beside the hole**: the one thing a player
        // coming back needs to see to know what happened here.
        if let Some(earth) = primitive_shared::types::block_drop(hole.fill) {
            let beside = (f64::from(at.0) + 0.5, f64::from(at.1) + 1.2, f64::from(at.2) + 0.5);
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(earth, 1, beside, (0.6, 0.4, 0.0), None, std::time::Instant::now());
        }
        ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
        crate::notify_mechanics(ctx, at.0, at.1, at.2);
        crate::broadcast_block(ctx, at, primitive_shared::types::BLOCK_AIR);
        if ctx.options.logging {
            println!("[caches] a {} dug up a cache at {at:?}", hole.by.name());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[test]
    fn a_cache_survives_the_grass_growing_over_it_and_comes_out_when_the_ground_goes() {
        let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
        let mut caches = Caches::new();
        caches.bury(AT, Stack::new(BLOCK_COPPER_INGOT, 12));
        assert!(caches.exposed(&world).is_empty(), "a cache under plain dirt was let out");
        world.set_block(AT.0, AT.1, AT.2, BLOCK_GRASS);
        assert!(caches.exposed(&world).is_empty(), "the turf greening over a cache let it out");
        world.set_block(AT.0, AT.1, AT.2, BLOCK_AIR);
        assert_eq!(caches.exposed(&world), vec![(AT, Stack::new(BLOCK_COPPER_INGOT, 12))]);
        assert!(caches.is_empty());
    }

    #[test]
    fn a_cache_survives_a_save_and_a_restart() {
        let dir = std::env::temp_dir().join(format!("primitive-caches-{}", std::process::id()));
        let mut caches = Caches::new();
        let jug = primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_GRAIN, 9);
        caches.bury(AT, jug);
        caches.bury((1, 2, 3), Stack::new(BLOCK_COPPER_INGOT, 5));
        caches.save(&dir).unwrap();
        let mut back = Caches::new();
        assert_eq!(back.load(&dir).unwrap(), 2);
        assert_eq!(back.at(AT), Some(jug), "the grain in a buried jug did not survive the restart");
        assert_eq!(back.at((1, 2, 3)), Some(Stack::new(BLOCK_COPPER_INGOT, 5)));
        assert!(!back.is_dirty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_boar_digs_up_meat_under_earth_and_never_ingots_or_meat_under_stone() {
        let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
        let beside = (AT.0 as f32 + 2.0, AT.1 as f32 + 1.0, AT.2 as f32);
        let mut rng = Rng::seeded(5);
        let mut caches = Caches::new();
        caches.bury(AT, Stack::new(BLOCK_COPPER_INGOT, 3));
        for _ in 0..200 {
            assert!(sniff_now(&mut caches, &world, &[(Species::Boar, beside)], &mut rng).is_empty());
        }
        // Meat under stone: nothing goes through it.
        world.set_block(AT.0, AT.1, AT.2, BLOCK_STONE);
        caches.unearth(AT);
        caches.bury(AT, Stack::new(BLOCK_RAW_MEAT, 3));
        for _ in 0..200 {
            assert!(sniff_now(&mut caches, &world, &[(Species::Boar, beside)], &mut rng).is_empty());
        }
        // A deer does not dig at all.
        world.set_block(AT.0, AT.1, AT.2, BLOCK_DIRT);
        for _ in 0..200 {
            assert!(sniff_now(&mut caches, &world, &[(Species::Deer, beside)], &mut rng).is_empty(), "a deer dug a cache");
        }
        // ...and a boar does, within a handful of sniffs.
        let dug = (0..60)
            .flat_map(|_| sniff_now(&mut caches, &world, &[(Species::Boar, beside)], &mut rng))
            .next()
            .expect("a boar beside a cache of meat under earth never dug it");
        assert_eq!(dug.at, AT);
        assert_eq!(dug.fill, BLOCK_DIRT);
        assert_eq!(dug.eaten.block, BLOCK_RAW_MEAT);
        assert!(caches.is_empty());
    }

    // ---- through the server: a player's gestures, a real world, a save ----

    use crate::butchering_tests::{a_hunter, hold, FLOOR};
    use primitive_shared::types::{is_set_down, BLOCK_SAND};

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

    /// Lays `stack` in the hole and puts `fill` over it, by the gestures.
    fn bury(ctx: &std::sync::Arc<crate::Context>, handle: &std::sync::Arc<crate::net::players::PlayerHandle>, stack: Stack, fill: BlockId) {
        hold(handle, Some(stack));
        crate::set_down_item(ctx, handle, HOLE);
        assert!(ctx.world.cached_block(HOLE.0, HOLE.1, HOLE.2).is_some_and(is_set_down), "nothing was laid in the hole");
        hold(handle, Some(Stack::new(fill, 4)));
        assert!(buries_here(ctx, HOLE, fill), "earth over a laid stack is not a burial");
        bury_from_hand(ctx, handle, HOLE, fill);
    }

    #[test]
    fn a_whole_stack_goes_into_a_hole_and_earth_over_it_leaves_nothing_but_earth() {
        let (ctx, handle, _rx) = a_hunter();
        a_hole(&ctx);
        bury(&ctx, &handle, Stack::new(BLOCK_COPPER_INGOT, 12), BLOCK_DIRT);
        // The world holds the earth, and only the earth.
        assert_eq!(ctx.world.cached_block(HOLE.0, HOLE.1, HOLE.2), Some(BLOCK_DIRT), "the hole is not plain earth");
        // **Nothing any client is sent about this cell knows it is a cache**:
        // no set-down message, no container behind it, nothing in the store
        // every container screen reads.
        assert!(crate::set_down_item_message(&ctx, HOLE).is_none(), "a buried cell still tells clients what lies in it");
        assert!(ctx.chests.lock().unwrap().contents(HOLE).is_empty(), "the stack stayed where a chest screen could read it");
        assert!(!primitive_shared::types::is_container(BLOCK_DIRT));
        // ...and it is in the list, whole: the set-down took all twelve.
        assert_eq!(ctx.caches.lock().unwrap().at(HOLE), Some(Stack::new(BLOCK_COPPER_INGOT, 12)));
        let pack = handle.state.lock().unwrap().inventory.clone();
        assert_eq!(pack.count(BLOCK_COPPER_INGOT), 0, "a hole took one ingot of twelve, as a table would");
        assert_eq!(pack.count(BLOCK_DIRT), 3, "the earth was not spent");
    }

    #[test]
    fn digging_the_cell_out_brings_the_stack_up_with_it() {
        let (ctx, handle, _rx) = a_hunter();
        a_hole(&ctx);
        bury(&ctx, &handle, Stack::new(BLOCK_COPPER_INGOT, 7), BLOCK_SAND);
        let before = ctx.items.lock().unwrap().len();
        // Every way a cell breaks into items comes through here, the spade's
        // last slice among them.
        assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, BLOCK_AIR));
        crate::spawn_block_drop(&ctx, BLOCK_SAND, HOLE);
        let items = ctx.items.lock().unwrap();
        assert!(items.len() > before, "the cache did not come up with the sand");
        assert!(
            items.iter().any(|item| item.block == BLOCK_COPPER_INGOT && item.count == 7),
            "the ingots are not lying in the hole"
        );
        drop(items);
        assert!(ctx.caches.lock().unwrap().is_empty(), "the cache is still listed after it was dug up");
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
        {
            let ctx = crate::test_context(settings(), crate::RunOptions::embedded());
            let pos = primitive_shared::types::ChunkPos::from_global(HOLE.0, HOLE.2).0;
            ctx.world.insert(ctx.world.generate(pos));
            ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, BLOCK_DIRT);
            ctx.caches.lock().unwrap().bury(HOLE, Stack::new(BLOCK_COPPER_INGOT, 3));
            crate::run_command(&ctx, "/save", crate::logic::commands::Permission::Operator, None);
            assert!(dir.join("caches.bin").exists(), "the save did not write the caches");
        }
        let ctx = crate::test_context(settings(), crate::RunOptions::embedded());
        assert_eq!(
            ctx.caches.lock().unwrap().at(HOLE),
            Some(Stack::new(BLOCK_COPPER_INGOT, 3)),
            "the cache did not come back with the world"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn earth_put_on_an_open_hole_with_nothing_in_it_is_only_earth() {
        let (ctx, _handle, _rx) = a_hunter();
        a_hole(&ctx);
        assert!(!buries_here(&ctx, HOLE, BLOCK_DIRT), "an empty hole was taken for a cache");
        // ...and a stack laid on a table is laid, one thing of it, not buried.
        assert!(ctx.caches.lock().unwrap().is_empty());
    }

    #[test]
    fn nothing_far_off_smells_a_cache() {
        let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
        let far = (AT.0 as f32 + SMELL_REACH + 3.0, AT.1 as f32, AT.2 as f32);
        let mut rng = Rng::seeded(9);
        let mut caches = Caches::new();
        caches.bury(AT, Stack::new(BLOCK_RAW_MEAT, 3));
        for _ in 0..300 {
            assert!(sniff_now(&mut caches, &world, &[(Species::Bear, far)], &mut rng).is_empty());
        }
    }
}
