//! Dropped stacks lying in the world.
//!
//! ## Why they exist
//!
//! Breaking a block used to credit the breaker's inventory directly.
//! That is simpler, and it quietly rules a lot out: you cannot see what
//! someone dropped, cannot give anything away, cannot mine with a full
//! pack and come back for the rest, and cannot throw anything out. An
//! item in the world is the object all of those need.
//!
//! ## Shape of the simulation
//!
//! Deliberately small. An item falls, lands, waits, and is absorbed by
//! the first player close enough. There is no item-to-item collision, no
//! stacking of nearby drops, and no bouncing: each of those costs a
//! per-pair pass over everything on the ground, and none of them is
//! visible next to a cube the size of a fist.
//!
//! Two bounds keep it finite: items expire, and there is a hard cap on
//! how many can exist at once. Without them a player mining continuously
//! into a full inventory is an unbounded allocation with a network cost
//! attached.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use primitive_shared::protocol::{entity_id, EntityId, EntityKind, EntitySource, EntityState};
use primitive_shared::packed::PackedChunk;
use primitive_shared::types::{BlockId, ChunkPos, CHUNK_SIZE_Y};

use crate::logic::world::World;

/// How long a dropped stack waits before it disappears.
///
/// Long enough to mine out a seam and come back for it, short enough
/// that a busy server is not carrying yesterday's litter.
pub const LIFETIME: Duration = Duration::from_secs(300);

/// How close a player has to be to pick something up, in blocks.
///
/// Measured to the nearest point of the player's *body*, not to a single
/// point on it. Measuring from chest height made the range depend on
/// where the item happened to sit vertically: a block broken underfoot
/// leaves its drop about two metres below the chest, which was outside
/// a range that felt generous at eye level. Clamping to the collider
/// first means an item beside your knee is as collectable as one beside
/// your head, and the number below means what it says.
const PICKUP_RANGE: f32 = 1.4;

/// Nothing at all can be picked up until it has existed this long.
///
/// A drop is a thing in the world, and a thing in the world has to be
/// *there* before it can be taken: mining a seam used to fill the pack
/// with blocks that never visibly existed, because the drop spawned and
/// was absorbed inside the same tick the block broke. Half a second is
/// long enough for the cube to pop out of the hole and land, which is
/// what makes mining read as picking things up rather than as blocks
/// teleporting into a counter.
///
/// It also gives every drop a moment in which it can be *seen* -- and,
/// standing over a full inventory, a moment in which the player can tell
/// that it was left behind.
pub const PICKUP_ARM_DELAY: Duration = Duration::from_millis(500);

/// A newly dropped stack ignores the player who threw it for this long.
///
/// Longer than the arming delay, and for a different reason: without it,
/// throwing something out is instantly undone, because the item spawns
/// on top of the player who dropped it and is picked straight back up.
const PICKUP_DELAY: Duration = Duration::from_millis(1200);

/// ...and after that, not while the thrower has **never stepped out of
/// reach of it** -- unless it has lain this long.
///
/// **The delay alone undid every throw a player made standing still.** The
/// lob is gentle on purpose (see `spawn_worn`), so a stack thrown down lands
/// inside `PICKUP_RANGE` of the feet that threw it, and 1.2 seconds later it
/// was back in the pack. That is a nuisance for litter and a wall for the
/// firepit: three sticks and a log *thrown on the ground* and struck is the
/// first fire there is (`strike_firepit`), and the sticks were gone again
/// before the flint came out -- the first-hour scenario could not light one
/// at all. So a throw stays thrown until its thrower has walked away from it
/// once, which is the moment "I want that back" can mean anything; walking
/// back over it then picks it up, as it always did.
///
/// The minute is for the one case that never walks away: somebody who threw
/// a stack, stood where they were, and forgot. Rejected: a longer
/// `PICKUP_DELAY`. Any number short enough not to feel like a lost item is
/// shorter than laying a firepit and finding the flint.
const RECLAIM_AFTER: Duration = Duration::from_secs(60);

/// How far the thrower's feet may shift from where they stood at the throw
/// and still count as standing there. Past it, the throw is theirs again.
///
/// **"Stepped out of reach" alone could not be met by walking over it.** A
/// stack thrown ahead lands about a reach off, usually just inside it, and
/// the player walks *towards* it -- never out of reach once -- so it lay
/// under their feet and would not come up ("предметы не подбираются, если их
/// выкинул игрок"). Walking at all is the same "I want that back" as walking
/// away; standing still to lay a firepit is still standing still. Half a
/// block: more than a shuffle while turning to aim, less than one stride.
const THROWER_WALKED: f64 = 0.5;

/// The most items that may exist at once.
///
/// A cap rather than a queue: past this, drops are simply not spawned.
/// Losing a block that a player already could not carry is a better
/// failure than an unbounded entity list on a busy server.
pub const MAX_ITEMS: usize = 2048;

const GRAVITY: f32 = -22.0;
const TERMINAL_VELOCITY: f32 = -30.0;
/// Horizontal drag per second while sliding after a landing.
const GROUND_DRAG_PER_SEC: f32 = 0.02;
/// How much speed a bounce keeps. Low: a dropped block should settle,
/// not skitter across the floor.
const BOUNCE: f32 = 0.25;
/// How much of its speed a thing in water keeps, per second.
///
/// High, because water is thick and the alternative is a floating log
/// that oscillates about the waterline until it despawns. Together with
/// the buoyancy above this settles a cork in about a second.
const WATER_DRAG_PER_SEC: f32 = 4.0;
/// Extra vertical damping, per second, while an item is only partly under.
///
/// The lift at the waterline is a spring (see `step_one`): a log pushed a
/// finger's width down gets back about eleven radians a second, and the
/// water's own drag alone -- scaled to the wet six tenths -- is a fifth of
/// what it takes to stop that ringing. It bobbed a dozen times before it
/// lay still. This makes it a little over half critical: one dip and a
/// rise, settled in half a second, which reads as a thing landing on water
/// rather than as a thing on a spring.
const SURFACE_DRAG_PER_SEC: f32 = 10.0;

/// How many cells an embedded item will climb looking for open space.
const UNSTICK_LIMIT: i32 = 4;

/// Side of an item's collider, in blocks. Matches what the client draws
/// -- a point-sized item visibly clips into walls its centre is clear
/// of, which is most of what made drops look wrong.
pub const ITEM_SIZE: f32 = 0.3;
const HALF: f32 = ITEM_SIZE / 2.0;

/// Side of a pickup-grid cell, in blocks.
///
/// The grid exists for the same reason `InterestGrid` does, one layer
/// down: `collect_near` used to walk every item in the world for every
/// player, every tick -- O(players x items) distance tests that nearly
/// all said no. Bucketing items by x/z means a pickup query reads the
/// 3x3 cells around the player and nothing else, and that window is only
/// exact while a cell is at least `PICKUP_RANGE` across -- an item
/// further than one cell away is then further than the range. A test
/// below pins the relationship.
///
/// No y axis, again like `InterestGrid`: the pickup range is under two
/// blocks, so a vertical dimension would triple the bookkeeping to skip
/// items the 3D distance test rejects for free.
const PICKUP_CELL: f32 = 2.0;

// Checked where it cannot be forgotten: if someone widens the pickup
// range past the cell, this is what says why drops would have stopped
// being collectable at the edge of the range.
const _: () = assert!(PICKUP_CELL >= PICKUP_RANGE);

/// How close two drops of the same block have to be to become one.
///
/// Merging is not a nicety. Mining a seam of sixty blocks made sixty
/// separate entities, each drawn as its own cube and each sent to every
/// nearby player twenty times a second -- a heap that looked like litter
/// and cost like a crowd.
const MERGE_RANGE: f32 = 0.9;

pub struct Item {
    pub id: EntityId,
    pub block: BlockId,
    pub count: u32,
    /// How worn it is, in the units `inventory::Stack::damage` counts.
    ///
    /// **Wear is a fact about the object, and the ground is not a
    /// repair bench.** A drop used to carry only a block and a count, so
    /// a half-spent axe thrown down and picked straight back up came
    /// back new -- a free repair for two clicks, and the same one
    /// through a broken chest, which spills its slots down this path.
    /// The inventory has fought exactly this three times already (see
    /// `Inventory::split_into`, `quick_move` and `tidy`); this is the
    /// fourth place an object could change on the way past.
    ///
    /// Not on the wire: `EntityKind::Item` carries what to draw, and a
    /// stack lying in the grass is drawn as its block whatever state it
    /// is in.
    pub damage: u32,
    pub position: (f64, f64, f64),
    velocity: (f32, f32, f32),
    spawned_at: Instant,
    /// Who dropped it, if anyone. See `PICKUP_DELAY`.
    dropped_by: Option<u64>,
    /// Whether the player who threw it has been within reach of it every
    /// time they were asked about since. See `RECLAIM_AFTER`.
    thrower_near: bool,
    /// Where the thrower's feet were the first time they were asked about
    /// it (the tick after the throw). See `THROWER_WALKED`.
    thrower_stood: Option<(f64, f64)>,
    resting: bool,
    /// A tumbleweed's rolling (`tumbleweeds::Rolling`): how far since its
    /// last skip, and whether a bush has it. Nought and false for every
    /// other drop, which never reads them.
    travelled: f32,
    snagged: bool,
}

impl Item {
    pub fn state(&self) -> EntityState {
        EntityState {
            id: self.id,
            kind: EntityKind::Item {
                block: self.block,
                count: self.count,
            },
            x: self.position.0,
            y: self.position.1,
            z: self.position.2,
        }
    }

    fn can_be_picked_up_by(&self, player: u64, now: Instant) -> bool {
        let age = now.duration_since(self.spawned_at);
        let wait = match self.dropped_by {
            // Yours for longer than anyone else's, so a throw is not
            // undone by the act of walking away from it.
            Some(owner) if owner == player => {
                return age >= PICKUP_DELAY && (!self.thrower_near || age >= RECLAIM_AFTER);
            }
            _ => PICKUP_ARM_DELAY,
        };
        age >= wait
    }

    /// Whether this drop is too new to take part in anything.
    ///
    /// Merging has to respect the delays as well as pickup does: a stack
    /// folded into an older pile inherits that pile's age and owner, and
    /// can be picked straight back up -- which is exactly what the two
    /// delays above exist to stop. A drop this new is also still in the
    /// air, so there is nothing for it to pile onto yet.
    fn is_settling(&self, now: Instant) -> bool {
        let age = now.duration_since(self.spawned_at);
        age < PICKUP_ARM_DELAY || (self.dropped_by.is_some() && age < PICKUP_DELAY)
    }
}

#[derive(Default)]
pub struct Items {
    items: Vec<Item>,
    /// The world's wind, as a vector (`raft::Wind::vector`), set by the tick
    /// before it steps: the one thing a tumbleweed needs that a drop does
    /// not (`tumbleweeds`). A field rather than an argument to `step` so the
    /// dozens of drops the tests throw about go on being stepped as they
    /// were, in a still world.
    wind: (f32, f32),
    /// How many stacks this simulation has ever put on the ground.
    /// **Not the id they are replicated under** -- see
    /// `protocol::EntitySource`.
    next_ordinal: u64,
    spawned: u64,
    collected: u64,
    expired: u64,
    /// Whether last tick still had settling items. Kept one tick so the
    /// merge pass runs once more *after* the last settle delay expires --
    /// that transition tick is exactly when a pile becomes mergeable, and
    /// gating on the current tick alone would skip it forever.
    had_settling: bool,
    /// cell -> indices into `items`, at `PICKUP_CELL` resolution. See
    /// that constant for why. Rebuilt whenever indices could have gone
    /// stale -- after the physics step, and after a pickup that emptied
    /// a stack -- and appended to on spawn, which is the one mutation
    /// that never moves anything already indexed.
    cells: HashMap<(i32, i32), Vec<u32>>,
}

/// The pickup-grid cell under a point.
#[inline]
fn pickup_cell(x: f64, z: f64) -> (i32, i32) {
    (
        (x / f64::from(PICKUP_CELL)).floor() as i32,
        (z / f64::from(PICKUP_CELL)).floor() as i32,
    )
}

impl Items {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn stats(&self) -> (u64, u64, u64) {
        (self.spawned, self.collected, self.expired)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Item> {
        self.items.iter()
    }

    pub fn states(&self) -> Vec<EntityState> {
        self.items.iter().map(|item| item.state()).collect()
    }

    /// Drops a stack, `at` being the **centre** of the item.
    ///
    /// Returns false if the cap refused it.
    pub fn spawn(
        &mut self,
        block: BlockId,
        count: u32,
        at: (f64, f64, f64),
        direction: (f32, f32, f32),
        dropped_by: Option<u64>,
        now: Instant,
    ) -> bool {
        self.spawn_worn(block, count, 0, at, direction, dropped_by, now)
    }

    /// The same, for something that has already been used.
    ///
    /// Every caller that has a whole `Stack` in its hand must come
    /// through here rather than through `spawn` -- the pack's `add_worn`
    /// exists for exactly the same reason and says exactly the same
    /// thing. `spawn` is for what the *world* produces, which is always
    /// new: a broken block, a felled tree, a killed animal.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_worn(
        &mut self,
        block: BlockId,
        count: u32,
        damage: u32,
        at: (f64, f64, f64),
        direction: (f32, f32, f32),
        dropped_by: Option<u64>,
        now: Instant,
    ) -> bool {
        if count == 0 || self.items.len() >= MAX_ITEMS {
            return false;
        }
        self.next_ordinal += 1;
        self.spawned += 1;
        self.items.push(Item {
            id: entity_id(EntitySource::Item, self.next_ordinal),
            block,
            count,
            damage,
            position: at,
            // A gentle lob. The first numbers threw everything several
            // blocks, so a broken block sailed off the ledge you mined
            // it from and a thrown stack landed out of reach.
            velocity: (direction.0 * 2.2, direction.1 * 2.2 + 1.4, direction.2 * 2.2),
            spawned_at: now,
            dropped_by,
            thrower_near: dropped_by.is_some(),
            thrower_stood: None,
            resting: false,
            travelled: 0.0,
            snagged: false,
        });
        // Indexed straight away rather than waiting for the next step:
        // spawns happen from connection tasks between steps, and the
        // cell snapshot the tick loop filters players by must not be
        // blind to them.
        self.cells
            .entry(pickup_cell(at.0, at.2))
            .or_default()
            .push((self.items.len() - 1) as u32);
        true
    }

    /// Sets the wind the next step rolls tumbleweeds in.
    pub fn set_wind(&mut self, wind: (f32, f32)) {
        self.wind = wind;
    }

    /// How many tumbleweeds lie or roll within `reach` of a point, across.
    /// See `tumbleweeds::MOST_NEAR`.
    pub fn tumbleweeds_near(&self, at: (f64, f64, f64), reach: f64) -> usize {
        self.items
            .iter()
            .filter(|item| crate::logic::tumbleweeds::is_tumbleweed(item.block))
            .filter(|item| (item.position.0 - at.0).powi(2) + (item.position.2 - at.2).powi(2) <= reach * reach)
            .count()
    }

    /// Advances the whole simulation one tick.
    pub fn step(&mut self, world: &World, dt: f32, now: Instant) {
        let mut any_moving = false;
        let wind = self.wind;
        // Back into the world's range after the move, as the animals are:
        // an item or a tumbleweed that rolled over the date line lies at the
        // west end of it (`primitive_shared::wrap`). The identity on a plane.
        let wrap = world.wrap();
        for item in &mut self.items {
            step_one(item, world, dt, wind);
            item.position.0 = wrap.wrap(item.position.0);
            any_moving |= !item.resting;
        }
        // A world of settled piles is the common case, and rebuilding
        // the merge buckets for it every tick found nothing every time:
        // resting items past their settle delay were all offered to each
        // other the tick that delay expired. Merging can only become
        // possible again when something moves, lands, or finishes
        // settling.
        let settling_now = self.items.iter().any(|item| item.is_settling(now));
        if any_moving || settling_now || self.had_settling {
            self.merge_nearby(now);
        }
        self.had_settling = settling_now;
        let before = self.items.len();
        // **A tumbleweed falls apart sooner** than a drop expires: it is dry
        // stems, and it has been blowing about since it broke loose.
        self.items.retain(|item| {
            let life = if crate::logic::tumbleweeds::is_tumbleweed(item.block) {
                crate::logic::tumbleweeds::LIFE
            } else {
                LIFETIME
            };
            now.duration_since(item.spawned_at) < life
        });
        self.expired += (before - self.items.len()) as u64;
        // Everything above may have moved items or shifted indices;
        // one rebuild covers all of it. O(items), once per tick --
        // which is the budget the whole grid exists to enforce.
        self.rebuild_cells();
    }

    /// Reindexes every item into its pickup cell.
    fn rebuild_cells(&mut self) {
        self.cells.clear();
        for (index, item) in self.items.iter().enumerate() {
            self.cells
                .entry(pickup_cell(item.position.0, item.position.2))
                .or_default()
                .push(index as u32);
        }
    }

    /// The set of cells that currently hold any item at all.
    ///
    /// Taken once per tick by the tick loop, so the per-player pickup
    /// pass can skip the items mutex -- and the player's own state lock
    /// -- for everyone standing nowhere near a drop, which on a large
    /// server is nearly everyone.
    pub fn occupied_cells(&self) -> HashSet<(i32, i32)> {
        self.cells.keys().copied().collect()
    }

    /// Destroys every stack within `radius` of a point and says how many
    /// stacks went.
    ///
    /// **Destroys, not collects.** The counterpart of `collect_near`,
    /// and the reason it is a separate call rather than a flag on that
    /// one: the two do opposite things to a player's afternoon, and a
    /// single function with a bool would be a function whose name does
    /// not say which. Added for `ItemsApi::clear_near`, which is the
    /// tidy-up a mod does after a fight rather than a way to take loot.
    ///
    /// A full scan rather than the 3x3 pickup window, because a mod may
    /// name any radius it likes and the window is sized for a player's
    /// arms. Not on any hot path: nothing in the game calls this.
    pub fn clear_near(&mut self, at: (f64, f64, f64), radius: f32) -> u32 {
        if !radius.is_finite() || radius < 0.0 {
            return 0;
        }
        let range_sq = f64::from(radius) * f64::from(radius);
        let before = self.items.len();
        self.items.retain(|item| {
            let (dx, dy, dz) = (
                item.position.0 - at.0,
                item.position.1 - at.1,
                item.position.2 - at.2,
            );
            dx * dx + dy * dy + dz * dz > range_sq
        });
        let gone = before - self.items.len();
        if gone > 0 {
            // Removal shifts indices, so the grid has to go with them --
            // the same rule `collect_near` follows when a stack empties.
            self.rebuild_cells();
        }
        gone as u32
    }

    /// Changes *what* each stack is, without touching where it is.
    ///
    /// `rewrite` is shown every item and answers the block it should
    /// now be, or `None` to leave it. Answers how many changed. Exists
    /// for the rot pass (`logic::rot`), which ages the meat lying in
    /// the grass by the same clock as the meat in a pack -- a drop that
    /// kept for ever would make the ground the best larder in the game.
    ///
    /// Deliberately **not** an `iter_mut` over the items. The pickup
    /// grid is indexed by position and rebuilt only when the step moves
    /// something; a caller handed `&mut Item` could move one between
    /// rebuilds and leave the grid pointing at the wrong cell. The
    /// block is the one field nothing else indexes on.
    pub fn rewrite_stacks(&mut self, mut rewrite: impl FnMut(&Item) -> Option<BlockId>) -> usize {
        let mut changed = 0;
        for item in &mut self.items {
            if let Some(block) = rewrite(item) {
                if block != item.block {
                    item.block = block;
                    changed += 1;
                }
            }
        }
        changed
    }

    /// [`Items::rewrite_stacks`] for what lives in the wear word as well as
    /// the id: a jug's goods (`seal`). Answers how many changed.
    pub fn rewrite_worn(&mut self, mut rewrite: impl FnMut(&Item) -> Option<(BlockId, u32)>) -> usize {
        let mut changed = 0;
        for item in &mut self.items {
            if let Some((block, damage)) = rewrite(item) {
                if (block, damage) != (item.block, item.damage) {
                    item.block = block;
                    item.damage = damage;
                    changed += 1;
                }
            }
        }
        changed
    }

    /// Whether a player standing at `feet` is close enough to any of
    /// these cells for a pickup to be possible. The 3x3 window around
    /// the player's cell, i.e. the same cells `collect_near` would read.
    pub fn any_within_reach(feet: (f64, f64, f64), occupied: &HashSet<(i32, i32)>) -> bool {
        let (cx, cz) = pickup_cell(feet.0, feet.2);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if occupied.contains(&(cx + dx, cz + dz)) {
                    return true;
                }
            }
        }
        false
    }

    /// Folds drops of the same block that have come to rest together.
    ///
    /// Mining a seam of sixty blocks otherwise leaves sixty entities:
    /// sixty cubes drawn, sixty states sent to every nearby player
    /// twenty times a second, and a heap that reads as litter rather
    /// than as a pile of stone.
    ///
    /// Bucketed by position rather than compared pairwise. The pairwise
    /// version is the obvious one and it is quadratic, which is exactly
    /// the wrong shape for the case that matters -- a lot of items in
    /// one place.
    fn merge_nearby(&mut self, now: Instant) {
        if self.items.len() < 2 {
            return;
        }
        use std::collections::HashMap;
        // One bucket per merge-range cube. Two items in the same bucket
        // are close enough to consider; anything further apart cannot be
        // in it.
        // Keyed by wear as well as by block, on the same rule
        // `Inventory::tidy` groups by: two objects that differ in how
        // spent they are are two objects. Nothing durable stacks past
        // one, so this never splits a pile that used to merge -- for
        // everything that does stack the damage is zero.
        let mut buckets: HashMap<(i32, i32, i32, BlockId, u32), usize> = HashMap::new();
        let mut merged_any = false;

        for index in 0..self.items.len() {
            let item = &self.items[index];
            // A stack that is still settling takes no part: merging it
            // into an older pile would hand it the older pile's age, and
            // the delays are the whole point.
            // ...nor a tumbleweed: two balls blown against one bush are two
            // balls, and one swallowing the other would be one vanishing.
            if item.count == 0 || item.is_settling(now) || crate::logic::tumbleweeds::is_tumbleweed(item.block) {
                continue;
            }
            let key = (
                (item.position.0 / f64::from(MERGE_RANGE)).floor() as i32,
                (item.position.1 / f64::from(MERGE_RANGE)).floor() as i32,
                (item.position.2 / f64::from(MERGE_RANGE)).floor() as i32,
                item.block,
                item.damage,
            );
            match buckets.get(&key).copied() {
                Some(into) if into != index => {
                    // What fits is the *block's* limit, not the global
                    // one: two dropped axes lying together are two axes,
                    // and a pile of them on the ground would be picked up
                    // as a slot full of axes -- see
                    // `blocks::BlockDef::stack`.
                    let limit = primitive_shared::types::stack_limit(item.block);
                    let room = limit.saturating_sub(self.items[into].count);
                    let moved = room.min(self.items[index].count);
                    if moved > 0 {
                        self.items[into].count += moved;
                        self.items[index].count -= moved;
                        // **A pile is as old as the newest thing in it.** The
                        // count went onto the older stack and its clock
                        // stayed, so stone mined onto a heap near the end
                        // of its five minutes expired with the heap seconds
                        // later.
                        let newer = self.items[index].spawned_at;
                        if newer > self.items[into].spawned_at {
                            self.items[into].spawned_at = newer;
                        }
                        merged_any = true;
                    }
                    // A stack that filled up stops being the target, so
                    // the next one starts a fresh pile instead of
                    // silently failing to merge forever.
                    if self.items[into].count >= limit {
                        buckets.insert(key, index);
                    }
                }
                _ => {
                    buckets.insert(key, index);
                }
            }
        }

        if merged_any {
            self.items.retain(|item| item.count > 0);
        }
    }

    /// Offers everything near a player to a callback, which returns how
    /// many of the stack it took.
    ///
    /// Written as a callback rather than returning a list because the
    /// caller holds the player's inventory lock: handing back items to
    /// be collected in a second pass means either holding that lock
    /// across the whole sweep or doing the distance work twice.
    /// `take` is handed the block, how many, and how worn -- and answers
    /// how many it took. The wear travels with the object: a pack that
    /// took a half-spent axe has to put a half-spent axe in a slot.
    pub fn take_lying_in(&mut self, cell: (i32, i32, i32), mut wanted: impl FnMut(BlockId) -> bool, count: u32) -> u32 {
        // Only what has come to rest in that cell: a stick still in the air
        // over a fire is not yet laid in it.
        let mut taken = 0;
        for item in self.items.iter_mut() {
            if taken == count {
                break;
            }
            let at = (
                item.position.0.floor() as i32,
                item.position.1.floor() as i32,
                item.position.2.floor() as i32,
            );
            if at != cell || item.count == 0 || !wanted(item.block) {
                continue;
            }
            let take = item.count.min(count - taken);
            item.count -= take;
            taken += take;
        }
        if taken > 0 {
            self.items.retain(|item| item.count > 0);
            self.rebuild_cells();
        }
        taken
    }

    /// How many of what `wanted` accepts are lying in a cell.
    pub fn count_lying_in(&self, cell: (i32, i32, i32), wanted: impl Fn(BlockId) -> bool) -> u32 {
        self.items
            .iter()
            .filter(|item| {
                wanted(item.block)
                    && (
                        item.position.0.floor() as i32,
                        item.position.1.floor() as i32,
                        item.position.2.floor() as i32,
                    ) == cell
            })
            .map(|item| item.count)
            .sum()
    }

    /// Takes up to `count` of what `wanted` accepts out of the stacks lying
    /// in one block cell, and answers how many it took.
    ///
    /// **What a firepit is laid from** (`primitive_shared::pit`):
    /// TerraFirmaCraft's fire is three sticks and a log *thrown on the
    /// ground* and struck, and the ground is this store. Taken only
    /// together -- the server counts first with `count_lying_in` and takes
    /// only when all of it is there -- so a strike short of a log costs
    /// nothing.
    ///
    /// Declared after its two helpers, above, for the reader's sake: this
    /// note is about all three.
    pub fn collect_near<F>(
        &mut self,
        player: u64,
        feet: (f64, f64, f64),
        now: Instant,
        mut take: F,
    ) where
        F: FnMut(BlockId, u32, u32) -> u32,
    {
        let range_sq = f64::from(PICKUP_RANGE * PICKUP_RANGE);
        // Only the 3x3 cells around the player, not the whole world --
        // see `PICKUP_CELL` for why that window loses nothing. The
        // distance test inside is unchanged.
        let mut emptied_any = false;
        let (cx, cz) = pickup_cell(feet.0, feet.2);
        for dz in -1..=1 {
            for dx in -1..=1 {
                let Some(bucket) = self.cells.get(&(cx + dx, cz + dz)) else {
                    continue;
                };
                for index in bucket {
                    let item = &mut self.items[*index as usize];
                    if item.count == 0 {
                        continue;
                    }
                    // Nearest point of the collider, then the distance
                    // to that.
                    let nearest_y = item
                        .position
                        .1
                        .clamp(feet.1, feet.1 + f64::from(primitive_shared::geometry::PLAYER_HEIGHT));
                    let (dx, dy, dz) = (
                        item.position.0 - feet.0,
                        item.position.1 - nearest_y,
                        item.position.2 - feet.2,
                    );
                    let within = dx * dx + dy * dy + dz * dz <= range_sq;
                    // The thrower stepping out of reach is what gives a
                    // throw back to them: see `RECLAIM_AFTER`. Asked before
                    // the delays, so a step away during them counts.
                    if item.dropped_by == Some(player) && item.thrower_near {
                        // ...and so is the thrower walking anywhere at all,
                        // towards it included: see `THROWER_WALKED`.
                        let stood = *item.thrower_stood.get_or_insert((feet.0, feet.2));
                        let (sx, sz) = (feet.0 - stood.0, feet.2 - stood.1);
                        if !within || sx * sx + sz * sz > THROWER_WALKED * THROWER_WALKED {
                            item.thrower_near = false;
                        }
                    }
                    if !within || !item.can_be_picked_up_by(player, now) {
                        continue;
                    }
                    let taken = take(item.block, item.count, item.damage).min(item.count);
                    item.count -= taken;
                    if taken > 0 {
                        self.collected += 1;
                    }
                    emptied_any |= item.count == 0;
                }
            }
        }
        // A partly collected stack stays; an emptied one goes -- and
        // removal shifts indices, so the grid is rebuilt with it. Only
        // when something was actually emptied: the common case is a
        // player walking past drops they cannot take, and that must
        // stay free.
        if emptied_any {
            self.items.retain(|item| item.count > 0);
            self.rebuild_cells();
        }
    }
}

fn step_one(item: &mut Item, world: &World, dt: f32, wind: (f32, f32)) {
    // **A tumbleweed rolls**, on dry ground: see `tumbleweeds`. In water
    // it is a drop like any other and floats, as dry stems do.
    if crate::logic::tumbleweeds::is_tumbleweed(item.block) && submerged_sized(world, item.position, crate::logic::tumbleweeds::RADIUS) == 0.0 {
        let mut ball = crate::logic::tumbleweeds::Rolling {
            position: item.position,
            velocity: item.velocity,
            on_ground: item.resting || supported_sized(world, item.position, crate::logic::tumbleweeds::RADIUS),
            travelled: item.travelled,
            snagged: item.snagged,
        };
        crate::logic::tumbleweeds::roll(&mut ball, wind, dt, &WorldGround(world));
        item.position = ball.position;
        item.velocity = ball.velocity;
        item.travelled = ball.travelled;
        item.snagged = ball.snagged;
        // Never resting: a ball in a wind is stepped every tick, and there
        // are a handful of them where there are thousands of drops.
        item.resting = false;
        return;
    }
    if item.resting && item.velocity.1 == 0.0 {
        // Still settled, and the ground has not moved. Skipping the
        // whole integration here is what keeps a field of dropped blocks
        // from costing anything per tick.
        //
        // **Unless the water lifts it harder than it weighs.** Resting
        // skipped the buoyancy along with everything else, so timber that
        // touched the bed of a pool a hand deep lay on the bottom for its
        // whole life -- the one picture `step_one` exists to prevent.
        // Asked only of things that float, so a field of stone on the
        // ground still costs a density lookup and nothing else.
        let lifted = primitive_shared::types::floats(item.block)
            && submerged(world, item.position)
                > primitive_shared::types::density(item.block) / primitive_shared::types::WATER_DENSITY;
        if supported(world, item.position) && !blocked(world, item.position) && !lifted {
            return;
        }
        item.resting = false;
    }

    // An item that has ended up inside something -- a block placed over
    // it, a landing that clipped a corner -- climbs out rather than
    // staying there forever.
    //
    // Without this a stuck drop is unreachable *and* immortal for its
    // whole five-minute lifetime, and since every one of them is sent to
    // every nearby player twenty times a second, a shaft full of them is
    // a real cost as well as a visible fault.
    if blocked(world, item.position) {
        unstick(item, world);
        return;
    }

    // **In water, weight stops being the whole story.**
    //
    // A dropped thing used to fall through a lake exactly as it falls
    // through air and lie on the bed: a log at the bottom of a river is
    // the one thing everybody knows is wrong. What decides it is
    // *density* -- see `types::density`, which is the material's, not
    // the item's weight -- and the arithmetic is Archimedes with the
    // volumes cancelled: the acceleration is gravity scaled by how much
    // heavier than water the thing is. Stone at 2.6 sinks at three
    // fifths of a fall; oak at 0.6 rises at two thirds of one.
    //
    // **On the part of the box that is under, not on the cell the middle
    // is in.** The lift used to be all or nothing: full buoyancy while the
    // centre was in a water cell, a full fall with no drag the moment it
    // left. A log arriving at the top rose out of its cell, dropped back
    // in at a whole g, was thrown up again, and did that twenty times a
    // second for its five minutes of life -- every floating thing in the
    // world twitching on the surface, which is what a player reported
    // ("предметы дергаются при всплытии"). Lift in proportion to the wet
    // fraction is a spring with its rest at the waterline instead of a
    // switch across it: timber rides six tenths under, fat nine, and
    // nothing chatters because nothing changes discontinuously.
    let wet = submerged(world, item.position);
    // **What lies in the water is wet** (`wet`), as the pack of a swimmer
    // is. A bundle of kindling thrown across the river, or a log floated
    // down it, used to come out of the water as dry as it went in -- the
    // crossing the wet pack makes a plan of was one throw.
    if wet > 0.0 {
        item.block = primitive_shared::wet::wetted(item.block);
    }
    if wet > 0.0 {
        let ratio = primitive_shared::types::density(item.block)
            / primitive_shared::types::WATER_DENSITY;
        item.velocity.1 += GRAVITY * (1.0 - wet / ratio.max(0.05)) * dt;
        // Water is thick. Without this a log leaving the bottom of a
        // lake arrives at the surface like a cork out of a bottle and
        // then falls back, for ever: the drag is what turns buoyancy
        // into a rise that settles. Scaled by how much is wet, so the
        // drag arrives with the water rather than all at once on a
        // corner.
        let damp = (1.0 - WATER_DRAG_PER_SEC * wet * dt).clamp(0.0, 1.0);
        // **Against the water, not the ground**: a river's current
        // (`WorldGen::river_current`) is what the drag pulls a floating
        // thing toward, so a log dropped in a river goes down it at the
        // river's speed -- the way a player loses a stick they dropped
        // swimming, and the way timber was moved before anybody had a
        // cart. Only what floats: a stone on the bed stays where it sank,
        // and asking the generator for a field of sunk stone would be the
        // one cost here that grows with the number of drops.
        //
        // **And the water the simulation is moving**, which the generator
        // knows nothing about: a log in a pond somebody has just cut into
        // goes out through the cut with the water, and one on a settled
        // pond stays where it is (`fluid::running`). Four reads, and only
        // for a floating thing that is in water at all.
        let (flow_x, flow_z) = if primitive_shared::types::floats(item.block) {
            let (rx, rz) =
                world.generator().river_current(item.position.0 as f32, item.position.1 as f32, item.position.2 as f32);
            let cell = (item.position.0.floor() as i32, item.position.1.floor() as i32, item.position.2.floor() as i32);
            let (sx, sz) = primitive_shared::fluid::running_velocity(primitive_shared::fluid::running(
                cell.0,
                cell.1,
                cell.2,
                &|x, y, z| world.cached_block(x, y, z),
            ));
            (rx + sx, rz + sz)
        } else {
            (0.0, 0.0)
        };
        item.velocity.0 = flow_x + (item.velocity.0 - flow_x) * damp;
        item.velocity.1 *= damp;
        item.velocity.2 = flow_z + (item.velocity.2 - flow_z) * damp;
        if wet < 1.0 {
            item.velocity.1 *= (-SURFACE_DRAG_PER_SEC * dt).exp();
        }
    } else {
        item.velocity.1 = (item.velocity.1 + GRAVITY * dt).max(TERMINAL_VELOCITY);
    }

    // Axis at a time against the item's real box.
    //
    // Testing a single point was the earlier version, and it is wrong in
    // a way that is easy to see: the item is drawn as a cube three
    // tenths of a block across, so its centre can be clear of a wall
    // while a third of it is buried in one. Sweeping the box means what
    // collides is what is drawn.
    // **The step in `f64`, and the collision too.** A stack a million
    // blocks out moved in sixteenths while its position was an `f32` --
    // a slow slide down a slope was a stack that stood still and then
    // jumped -- and at ten million a whole block a tick, which is a stone
    // that falls into the ground it should have landed on. See
    // `geometry::for_each_block_box_f64` for the boxes' half of it.
    let step = (
        f64::from(item.velocity.0 * dt),
        f64::from(item.velocity.1 * dt),
        f64::from(item.velocity.2 * dt),
    );

    let try_x = (item.position.0 + step.0, item.position.1, item.position.2);
    if blocked(world, try_x) {
        item.velocity.0 = -item.velocity.0 * BOUNCE;
    } else {
        item.position = try_x;
    }

    let try_z = (item.position.0, item.position.1, item.position.2 + step.2);
    if blocked(world, try_z) {
        item.velocity.2 = -item.velocity.2 * BOUNCE;
    } else {
        item.position = try_z;
    }

    // Whether this tick ended with the item in contact with a surface
    // it could rub against. Read by the friction at the bottom, which
    // is the only thing that has any business knowing it.
    let mut on_ground = false;

    let try_y = (item.position.0, item.position.1 + step.1, item.position.2);
    if let Some(top) = overlap_top(world, try_y) {
        if item.velocity.1 <= 0.0 {
            on_ground = true;
            // Landed. Sit exactly on top of whatever stopped it, so the
            // cube rests on the surface rather than half through it.
            //
            // **On the surface, not on the ceiling of its cell.** This
            // was `(try_y.1 - HALF).floor() + 1.0 + HALF`, which is the
            // same number for anything filling its cell and three
            // quarters of a block wrong over a campfire -- see
            // `overlap_top` for the bounce that produced. It is also
            // right for a drop that fell far enough in one tick to have
            // its box in two cells at once, where the old line settled
            // it inside the floor.
            item.position.1 = top + f64::from(HALF);
            if item.velocity.1 < -3.0 {
                // A real drop bounces once rather than stopping dead.
                item.velocity.1 *= -BOUNCE;
            } else {
                item.velocity = (0.0, 0.0, 0.0);
                item.resting = true;
            }
        } else {
            item.velocity.1 = 0.0; // clipped a ceiling
        }
    } else {
        item.position = try_y;
    }

    // **Friction is what the ground does, and it was being done by the
    // air.** This ran every tick, flying included, at ninety-eight per
    // cent of the horizontal speed per second -- so a throw arrived at
    // the ground with eighteen per cent of what it left with, and a
    // gentle lob became a drop at the player's feet.
    //
    // What that cost is not a number in a file. The thrower's eye is
    // 1.62 up; a stack landing 0.96 blocks in front of them is 57 degrees
    // below the horizon, and the bottom edge of the frame is half the
    // field of view -- 35 degrees at the default 70. The item lands
    // *just past the bottom of the screen*, which is what "выкидываю
    // предметы -- их не видно" is. Without the drag in flight the same
    // throw carries about 1.36 blocks, some 20 degrees down, well inside
    // the frame.
    //
    // The fix is not a bigger throw. A faster lob with the same air
    // drag would still arrive dead and would sail off every ledge it
    // was mined from -- see the note on `spawn_worn`'s velocity, which
    // is where that was already tried once. What was wrong was applying
    // a *ground* number in the air, and the constant has said so since
    // it was written.
    //
    // The slide it is named for is untouched: an item still in contact
    // with a surface -- which is every tick of a bounce, and the moment
    // of a landing -- is scrubbed exactly as before.
    if on_ground {
        let drag = GROUND_DRAG_PER_SEC.powf(dt);
        item.velocity.0 *= drag;
        item.velocity.2 *= drag;
    }
}

/// Lifts an item out of the block it is inside.
///
/// Upwards, and only a few cells: straight up is the direction with
/// open sky at the end of it, and a bounded search means a drop sealed
/// into bedrock stops costing anything rather than looping.
fn unstick(item: &mut Item, world: &World) {
    item.velocity = (0.0, 0.0, 0.0);
    for _ in 0..UNSTICK_LIMIT {
        item.position.1 += 1.0;
        if !solid_at(world, item.position) {
            item.resting = false;
            return;
        }
    }
    // Buried past reach. Leave it where it is; the lifetime will clear
    // it, and it is not worth more work than that.
    item.resting = true;
}

fn solid_at(world: &World, at: (f64, f64, f64)) -> bool {
    let (x, y, z) = (
        at.0.floor() as i32,
        at.1.floor() as i32,
        at.2.floor() as i32,
    );
    match world.cached_block(x, y, z) {
        // Inside the block, not merely in its cell -- and the block is
        // not always the cell on the flat either. This used to be a
        // height test, which is right for a layer of soil and wrong for
        // a drying rack: a frame of poles is two and a half sixteenths
        // deep in the middle of its cell, so a drop lying beside one
        // read as buried in it and `unstick` shot it a metre into the
        // air. `geometry::block_box` is the same shape the player's
        // collider walks into.
        // ...and a leaning palm's slices, asked with the palm round them, so
        // a coconut shaken down beside the trunk is buried in the bark a
        // player walks into and not in the cell it leans out of.
        Some(block) => {
            let mut inside = false;
            let near = |dx: i32, dy: i32, dz: i32| {
                world.cached_block(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
            };
            primitive_shared::geometry::for_each_block_box_f64(block, x, y, z, near, |min, max| {
                inside |= (min[0]..max[0]).contains(&at.0)
                    && (min[1]..max[1]).contains(&at.1)
                    && (min[2]..max[2]).contains(&at.2);
            });
            inside
        }
        None => false,
    }
}

/// How much of an item's box is under water, 0 (dry) to 1 (sunk).
///
/// **A fraction, where it used to be a yes or no about the middle.** The
/// yes or no was chosen so a corner dipping would not flip the buoyancy
/// on and off -- and then the middle flipped it instead, at exactly the
/// waterline, which is where a floating thing spends its whole life. A
/// fraction has nothing to flip. See `step_one`.
///
/// Measured to the water's drawn surface in each cell
/// (`fluid::surface_height_with_above`) rather than to the cell's
/// ceiling: the top cell of a pool stops short of the top of its cell,
/// and measuring to the ceiling floated everything that far above the
/// water it was drawn on.
fn submerged(world: &World, centre: (f64, f64, f64)) -> f32 {
    submerged_sized(world, centre, HALF)
}

/// `submerged`, for a thing `half` across either way from its middle: a
/// tumbleweed (`tumbleweeds::RADIUS`).
fn submerged_sized(world: &World, centre: (f64, f64, f64), half: f32) -> f32 {
    use primitive_shared::types::{is_liquid, BLOCK_AIR};
    let (x, z) = (centre.0.floor() as i32, centre.2.floor() as i32);
    // Height never leaves a few hundred, so this half stays in `f32`.
    let (bottom, top) = (centre.1 as f32 - half, centre.1 as f32 + half);
    let mut wet = 0.0;
    for y in bottom.floor() as i32..=top.floor() as i32 {
        let Some(block) = world.cached_block(x, y, z) else {
            continue;
        };
        if !is_liquid(block) {
            continue;
        }
        let above = world.cached_block(x, y + 1, z).unwrap_or(BLOCK_AIR);
        let surface = y as f32 + primitive_shared::fluid::surface_height_with_above(block, above);
        wet += (top.min(surface) - bottom.max(y as f32)).max(0.0);
    }
    (wet / (2.0 * half)).clamp(0.0, 1.0)
}

/// Whether an item centred here would overlap anything solid.
///
/// Every cell the box touches, not just the one its centre is in.
fn blocked(world: &World, centre: (f64, f64, f64)) -> bool {
    overlap_top(world, centre).is_some()
}

/// The top of the highest block box an item centred here overlaps, or
/// `None` if it is clear of everything.
///
/// **The height, not merely the fact.** A landing used to be settled
/// with `(bottom).floor() + 1.0`, which is the top of the *cell* -- and
/// that is only the top of the block while every block fills its cell.
/// A campfire fills a quarter of one and a backpack half, so a drop that
/// landed on either was lifted to the ceiling of the cell, found nothing
/// under it on the next tick, fell back to the real surface, and was
/// lifted again: **"на полу блоках те начинают прыгать"**, at twenty
/// ticks a second, for the whole five minutes a drop lives.
///
/// Every cell the box touches is scanned rather than stopping at the
/// first hit, because the first hit is not necessarily the highest --
/// a drop straddling a campfire and the full block beside it has to
/// rest on the block. It is at most eight comparisons, inside the
/// column lookup that already dominates this.
fn overlap_top(world: &World, centre: (f64, f64, f64)) -> Option<f64> {
    overlap_top_sized(world, centre, HALF)
}

/// `overlap_top`, for a thing `half` across either way from its middle: a
/// tumbleweed (`tumbleweeds::RADIUS`), which is bigger than a drop and must
/// stop where it is drawn stopping.
fn overlap_top_sized(world: &World, centre: (f64, f64, f64), half: f32) -> Option<f64> {
    // A hair inside the faces, so an item resting exactly on a surface
    // does not read as intersecting it.
    let e = f64::from(half) - 1e-3;
    let (x0, y0, z0) = (
        (centre.0 - e).floor() as i32,
        (centre.1 - e).floor() as i32,
        (centre.2 - e).floor() as i32,
    );
    let (x1, y1, z1) = (
        (centre.0 + e).floor() as i32,
        (centre.1 + e).floor() as i32,
        (centre.2 + e).floor() as i32,
    );
    // Chunk resolved once per column rather than per cell: the eight
    // cells of the box are almost always in one chunk, and going through
    // `cached_block` for each was eight shard locks and hash lookups per
    // call -- for every resting item, every tick.
    let mut cache: Option<(ChunkPos, Option<Arc<PackedChunk>>)> = None;
    let mut highest: Option<f64> = None;
    for z in z0..=z1 {
        for x in x0..=x1 {
            let (pos, lx, lz) = ChunkPos::from_global(x, z);
            if !matches!(&cache, Some((cached, _)) if *cached == pos) {
                cache = Some((pos, world.cached(pos)));
            }
            let Some((_, Some(chunk))) = &cache else {
                continue;
            };
            for y in y0..=y1 {
                if y < 0 || y as usize >= CHUNK_SIZE_Y {
                    continue;
                }
                // How much of the cell the block fills is part of the
                // answer, because some blocks do not fill theirs: an
                // item dropped on a campfire should lie *on* it, not
                // float at the top of its cell.
                //
                // **And across, not only up.** A drying rack is a full
                // cell tall and two and a half sixteenths deep, so a
                // height alone said a drop anywhere in the rack's cell
                // rests at the rack's top -- an item hanging in the air
                // beside the frame, at head height, with nothing under
                // it. The horizontal test is why this asks
                // `geometry::block_box` rather than `collision_height`:
                // it is the same box the player's collider walks into,
                // which is what stops a drop resting where a player
                // cannot reach it.
                let block = chunk.get(lx, y as usize, lz);
                // **A drop falls through a canopy.** Leaves are a solid
                // cell for a player -- you can stand on a treetop, and
                // that stays true -- but for something falling out of
                // one they are branches with gaps in them. An apple
                // picked out of an orchard used to land *on* the leaves
                // it grew in and sit there, out of reach unless the
                // player climbed after it, which is a bug that looks
                // exactly like a bug. Everything a tree gives up --
                // apples, sticks, a robbed nest, the fruit knocked out
                // of a canopy by a felled trunk -- now reaches the
                // ground, which is where a player is standing.
                //
                // It is the item's rule and not the world's: nothing
                // about the block changes, so the mesher, the collider
                // and the lighting are untouched. See
                // `types::is_canopy`.
                if primitive_shared::types::is_leafy(block) {
                    continue;
                }
                // A leaning palm's slices are asked with the palm round
                // them (`geometry::for_each_block_box`): a coconut shaken
                // down against the trunk rests on the bark it can see.
                let near = |dx: i32, dy: i32, dz: i32| {
                    world.cached_block(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
                };
                primitive_shared::geometry::for_each_block_box_f64(block, x, y, z, near, |bmin, bmax| {
                    if centre.0 - e < bmax[0]
                        && centre.0 + e > bmin[0]
                        && centre.2 - e < bmax[2]
                        && centre.2 + e > bmin[2]
                        && centre.1 - e < bmax[1]
                    {
                        highest = Some(highest.map_or(bmax[1], |best: f64| best.max(bmax[1])));
                    }
                });
            }
        }
    }
    highest
}

/// Whether there is something directly under a resting item.
fn supported(world: &World, at: (f64, f64, f64)) -> bool {
    blocked(world, (at.0, at.1 - 0.05, at.2))
}

/// ...and under a thing `half` from its middle to its bottom.
fn supported_sized(world: &World, at: (f64, f64, f64), half: f32) -> bool {
    overlap_top_sized(world, (at.0, at.1 - 0.05, at.2), half).is_some()
}

/// The world as a tumbleweed asks it (`tumbleweeds::Ground`): the same boxes
/// a drop lands on, at the ball's size.
struct WorldGround<'a>(&'a World);

impl crate::logic::tumbleweeds::Ground for WorldGround<'_> {
    fn top(&self, centre: (f64, f64, f64), half: f32) -> Option<f64> {
        overlap_top_sized(self.0, centre, half)
    }
    fn block(&self, cell: (i32, i32, i32)) -> BlockId {
        self.0.cached_block(cell.0, cell.1, cell.2).unwrap_or(primitive_shared::types::BLOCK_AIR)
    }
}

#[cfg(test)]
#[path = "items_tests.rs"]
mod tests;
