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
//! Small. An item falls, lands, and lies where it landed until somebody
//! **bends down for it** (`pick_up`, a player's `ClientMessage::PickUp`) or
//! it expires. It used to be absorbed by the first player to walk within
//! reach, and that is gone: nobody gathers a field of stones by walking
//! across it, an arrow does not jump out of a tree into a passing quiver,
//! and the stick a player threw down by a firepit was forever being taken
//! back by the feet that threw it (see the history in `CHANGELOG.md`, and
//! the three timers this file used to carry to fight it).
//!
//! **Things lying still are in each other's way** (`Heap`). They used to be
//! points to one another, so ten things tipped out of a pack in one cell lay
//! at one middle, each inside the other nine -- a lump of ten pictures
//! through each other, its insides showing through as black where one
//! model's faces lay in the next one's shadow ("предметы складываются в кучу,
//! и у кучи сломанный свет"). Now a drop that lands on something lying still
//! rests on it if that something can bear it and it came down on top of it,
//! and otherwise is laid at the nearest place beside it (`settle`); and one
//! moving sideways into something lying still stops against it. A heap is two deep at most -- the ground, and a
//! thing on a block -- so it spreads as gravel off a shovel spreads, and
//! never builds a tower or a wall.
//!
//! The heap is asked only of things that are moving: a field of resting
//! drops is still a field of early returns (`step_one`), and the index of
//! what is lying still is rebuilt once a tick, in the pass that was already
//! there.
//!
//! Two bounds keep it finite: items expire, and there is a hard cap on
//! how many can exist at once. Without them a player mining continuously
//! into a full inventory is an unbounded allocation with a network cost
//! attached. **And they outlive a quit** (`save`, `load`): a stone left by a
//! firepit and a skin dropped to make room are where they were, five
//! minutes counted from when they fell and not from when the server last
//! started.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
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

/// How long a fresh drop is still settling: popping out of its hole or
/// landing from a throw, and not yet a thing that merges into a pile
/// (`is_settling`).
///
/// It used to be the delay before anything could be *picked up* as well
/// -- mining a seam filled the pack with blocks that never visibly
/// existed, absorbed the tick they spawned -- and a thrown stack had two
/// more timers on top of it so the feet that threw it would not walk it
/// straight back up. Picking up is a hand now (`pick_up`), and a hand
/// reaches only for what the eye has found, so none of that is needed;
/// what is left is the half second a drop is in the air.
pub const SETTLE: Duration = Duration::from_millis(500);

/// The most items that may exist at once.
///
/// A cap rather than a queue, but **not one that decides by who came
/// first.** It used to: past it, every drop was simply not spawned, and the
/// ground was a shared pool anybody could fill -- a few hundred stones thrown
/// on a public server, and the next chest broken open spilled into nothing,
/// a body's overflow vanished, a mined block dropped nothing. Now what was
/// thrown gives way to what the world lets go (`spawn_worn`), a player can
/// fill no more than their share of it (`MAX_PER_PLAYER`), and what came out
/// of a chest or a body is never refused at all (`spawn_kept`).
pub const MAX_ITEMS: usize = 2048;

/// **How many drops one player's hand may have on the ground at once.** A
/// throw past it is refused and the stack stays in the pack, as a throw at
/// the cap always was. A sixteenth of the cap: room for a player clearing
/// out a pack at a time, and sixteen of them throwing together still leave
/// the world's own drops a place -- which they take from the oldest thrown
/// thing anyway.
pub const MAX_PER_PLAYER: usize = MAX_ITEMS / 16;

/// Past this even a chest's contents are refused: the one bound on the list
/// that nothing can lift. Four caps -- a server broken into far enough to
/// reach it has bigger troubles than one more spilled chest.
const HARD_CEILING: usize = MAX_ITEMS * 4;

const GRAVITY: f32 = -22.0;
const TERMINAL_VELOCITY: f32 = -30.0;
/// **How a thing comes down is `landing::landing`** of the thing against
/// the block it lands on: how much of the blow it keeps, how hard the ground
/// grips it (a skid loses the grip times gravity a second, a landing the
/// grip times its blow -- `scrub`), and how much of its run goes into the
/// tumble. A hide flops, a coconut rolls, a stone digs into turf and rings
/// off rock.
///
/// **It was a drag, two hundredths of the speed kept per second** -- a share
/// lost, not a speed: a fast thing touched down, lost a fifth in the tick of
/// the hop, sailed on at nearly the speed it arrived with, and on the next
/// touch was stopped dead by the settle, which zeroes every axis. A hop on
/// and a halt from full speed in one tick, the owner: "физика приземления
/// предмета странная и не реалистичная". Friction takes the same speed off
/// whatever is left, so a slide slows evenly and ends where it would.
/// Slower than this along the ground, a thing on it has stopped, in blocks a
/// second: a slide that friction would end within a tick or two.
const SLIDE_STOP: f32 = 0.3;
/// How much speed a bounce off a *wall* keeps. Low: a dropped block should
/// settle, not skitter across the floor. A landing asks `landing::landing`.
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

/// Half the width a thing that is **not** a cube is drawn across, which is
/// how much ground it takes up beside another thing (`footprint`).
///
/// The client draws a sprite or a model half again the size of the box it
/// is moved in (`entities::ITEM_DRAWN`), because a plate of a picture reads
/// smaller than a cube of the same measurement. Against the world that is
/// left alone -- the box is what keeps a drop out of a wall. Against
/// another drop it is not: two hides a box apart are two pictures a third
/// inside each other, which is the fault the heap exists to end.
const DRAWN_HALF: f32 = ITEM_SIZE * 1.5 / 2.0;

/// How many layers a heap may have: the ground, and one thing lying on
/// another. A third comes down on the second, finds nothing that will
/// bear it, and is laid beside the heap (`settle`) -- which is what keeps
/// a heap a heap.
///
/// Two rather than three because what makes a pile look like one is that
/// it is wider than it is tall; and because a thing the client draws flat
/// only ever lies on a block (`bears`), a third layer would be a block on a
/// block on a block -- the beginning of a wall made of drops.
const LAYERS: u8 = 2;

/// How far from where it came down a drop looks for a place in a heap, in
/// blocks: a little over two drawn widths. Further than that a heap does not
/// spill on its own -- in a hole a block wide there is no place, and the
/// drop lies where it came down, the way a crowded hole fills up.
const SPILL_REACH: f64 = 1.0;

/// The step between the places it tries, outward and around: a third of a
/// drawn width, fine enough that a heap packs side by side rather than in a
/// grid of gaps.
const SPILL_STEP: f64 = 0.15;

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
    /// Who dropped it, if anyone: nobody for what the world let go.
    dropped_by: Option<u64>,
    resting: bool,
    /// Lying on another drop rather than on the world (`Heap`): its layer is
    /// the second, and what holds it up is asked every tick it lies there,
    /// so that taking the stone from under it lets it fall.
    on_item: bool,
    /// A tumbleweed's rolling (`tumbleweeds::Rolling`): how far since its
    /// last skip, and whether a bush has it. Nought and false for every
    /// other drop, which never reads them.
    travelled: f32,
    snagged: bool,
    /// What came out of a chest or a body (`Items::spawn_kept`): never the
    /// one to give way to make room for another drop.
    kept: bool,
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

    /// Who let it go, if anybody did: `None` for what the world dropped.
    pub fn dropped_by(&self) -> Option<u64> {
        self.dropped_by
    }

    /// Whether this drop is too new to merge into a pile: still in the
    /// air, so there is nothing for it to pile onto yet. See `SETTLE`.
    fn is_settling(&self, now: Instant) -> bool {
        now.duration_since(self.spawned_at) < SETTLE
    }
}

/// How far a drop reaches out from its middle across the ground, against
/// another drop: a box's half for a thing drawn as a cube, the drawn half
/// for anything drawn as a picture or a model. See `DRAWN_HALF`.
pub fn footprint(block: BlockId) -> f32 {
    if bears(block) {
        HALF
    } else {
        DRAWN_HALF
    }
}

/// Whether another drop can lie on top of this one: **a block, drawn as the
/// cube its box is.** Something drawn flat -- a hide, a knife, an apple's
/// picture -- is drawn at the floor of its box (`entities::lying_lift`), so
/// a thing resting on its box's top would hang a hand's breadth over it in
/// the air; and a model is drawn taller than its box. A block whose cube
/// fills the box exactly is the one thing whose top is where it looks.
pub fn bears(block: BlockId) -> bool {
    use primitive_shared::types as t;
    t::is_opaque(block) && !t::is_item(block) && !t::is_cross(block) && !t::is_flat(block)
}

/// One drop lying still, as the heap sees it.
#[derive(Clone, Copy)]
struct Lying {
    at: (f64, f64, f64),
    /// `footprint`.
    reach: f64,
    /// `bears`, and not already lying on something: the second layer
    /// bears nothing (`LAYERS`).
    bears: bool,
}

/// **What a moving drop meets besides the world**: every drop lying still,
/// by the block column its middle is in. Built once a tick before the step
/// and kept up to date through it -- a drop that comes to rest is in the way
/// of the next one stepped the same tick, which is what stops two things
/// tipped out together landing in each other.
///
/// Rejected: **pairs, every tick.** The obvious version is every drop
/// against every other, and that is quadratic in the case that matters,
/// a lot of drops in one place. Rejected too: **the heap only at the end
/// of a tick, pushing apart whatever ended up overlapping.** That is the
/// shape that makes towers and explosions: a push decides nothing about
/// *which way up* two things are, and a drop pushed out sideways into a
/// third gets pushed again. Meeting things on the way down is what
/// decides who is on top.
struct Heap {
    lying: Vec<Option<Lying>>,
    columns: HashMap<(i32, i32), Vec<u32>>,
}

impl Heap {
    fn new(items: &[Item]) -> Self {
        let mut heap = Heap { lying: vec![None; items.len()], columns: HashMap::new() };
        for (index, item) in items.iter().enumerate() {
            heap.update(index, item);
        }
        heap
    }

    /// Says what `item` (at `index`) is now: lying still, or not.
    fn update(&mut self, index: usize, item: &Item) {
        let still = item.resting && !crate::logic::tumbleweeds::is_tumbleweed(item.block) && item.count > 0;
        let was = self.lying[index].is_some();
        self.lying[index] = still.then(|| Lying {
            at: item.position,
            reach: f64::from(footprint(item.block)),
            bears: bears(item.block) && !item.on_item && LAYERS > 1,
        });
        if still && !was {
            // A drop that has just come to rest is filed where it lies. One
            // that was lying and is no longer stays filed: the column only
            // says where to look, `lying` says what is there.
            let column = (item.position.0.floor() as i32, item.position.2.floor() as i32);
            let filed = self.columns.entry(column).or_default();
            if !filed.contains(&(index as u32)) {
                filed.push(index as u32);
            }
        }
    }

    /// Every drop lying still near `at`, other than `me`.
    fn near(&self, me: usize, at: (f64, f64, f64)) -> impl Iterator<Item = (usize, Lying)> + '_ {
        let (cx, cz) = (at.0.floor() as i32, at.2.floor() as i32);
        (-1..=1)
            .flat_map(move |dz| (-1..=1).map(move |dx| (cx + dx, cz + dz)))
            .filter_map(move |column| self.columns.get(&column))
            .flatten()
            .filter_map(move |&j| {
                let j = j as usize;
                (j != me).then_some(()).and(self.lying[j].map(|lying| (j, lying)))
            })
    }

    /// The highest drop lying still that a drop of half-width `reach` at
    /// `at` has come down onto: their footprints overlap, its bottom is
    /// below the other's top, and its middle is still above the other's.
    fn under(&self, me: usize, at: (f64, f64, f64), reach: f64) -> Option<Lying> {
        let h = f64::from(HALF);
        self.near(me, at)
            .filter(|(_, other)| {
                let across = reach + other.reach - 1e-3;
                (at.0 - other.at.0).abs() < across
                    && (at.2 - other.at.2).abs() < across
                    && at.1 - h < other.at.1 + h - 1e-3
                    && at.1 > other.at.1
            })
            .map(|(_, other)| other)
            .max_by(|a, b| a.at.1.total_cmp(&b.at.1))
    }

    /// Whether a drop of half-width `reach` at `at` would be inside a drop
    /// lying still beside it: footprints overlapping at the same height.
    fn beside(&self, me: usize, at: (f64, f64, f64), reach: f64) -> bool {
        self.near(me, at).any(|(_, other)| heap_overlaps(at, reach, &other))
    }
}

/// Which way round a drop starts looking for its place in a heap
/// (`settle`): an angle of its own, the golden angle by its id, so ten
/// things tipped out at one point do not all take the first place on the
/// same side and a heap comes out round rather than lopsided.
fn own_angle(id: EntityId) -> f64 {
    // By the low bits: an id carries its source in its top ones, and an angle
    // of 2^50 radians has a sixteenth of a turn between neighbouring floats.
    ((id % 4096) as f64 * 2.399_963).rem_euclid(std::f64::consts::TAU)
}

thread_local! {
    /// The ids spawned on this thread while [`spawned_by_this_thread`] is
    /// listening. Per thread, because what a drop spawned is what *this*
    /// handler spawned, and every other handler is on another thread or
    /// after this one.
    static RECORDING: std::cell::RefCell<Option<Vec<EntityId>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `drop`, and answers it along with the id of every stack it put on
/// the ground (`Items::take_these`).
pub fn spawned_by_this_thread<T>(drop: impl FnOnce() -> T) -> (T, Vec<EntityId>) {
    let outer = RECORDING.with(|recording| recording.borrow_mut().replace(Vec::new()));
    let answer = drop();
    let ids = RECORDING.with(|recording| std::mem::replace(&mut *recording.borrow_mut(), outer)).unwrap_or_default();
    // Nested, the outer listener hears these too.
    RECORDING.with(|recording| {
        if let Some(outer) = recording.borrow_mut().as_mut() {
            outer.extend(ids.iter().copied());
        }
    });
    (answer, ids)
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
}

/// What a hand took off the ground (`Items::pick_up`): what it was, how
/// many went into the pack, and where it had been lying -- for the sound,
/// which is played where the thing was.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Taken {
    pub block: BlockId,
    pub count: u32,
    pub at: (f64, f64, f64),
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
        if count == 0 {
            return false;
        }
        match dropped_by {
            // A hand's drop: refused past the player's share or the cap, and
            // the caller gives the stack back (`throw_from_slot`).
            Some(player) => {
                if self.items.len() >= MAX_ITEMS || self.thrown_by(player) >= MAX_PER_PLAYER {
                    return false;
                }
            }
            // The world's drop -- a block broken, an animal killed: the
            // oldest thrown thing makes room, then the oldest of the world's
            // own litter. Only a ground of nothing but chests' contents
            // refuses it.
            None => {
                if self.items.len() >= MAX_ITEMS && !self.make_room() {
                    return false;
                }
            }
        }
        self.push(block, count, damage, at, direction, dropped_by, now, false);
        true
    }

    /// **A thing already moving**, the world's drop: at exactly `velocity`,
    /// not the lob a hand's `direction` is made into (`push`). For a thrown
    /// thing coming off what it met (`throwing::rebound_off`): put through
    /// the lob, the hop off the grass was doubled and a lift added to it, and
    /// a stick that struck the ground flat came up off it like a ball.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_moving(
        &mut self,
        block: BlockId,
        count: u32,
        damage: u32,
        at: (f64, f64, f64),
        velocity: (f32, f32, f32),
        now: Instant,
    ) -> bool {
        if !self.spawn_worn(block, count, damage, at, (0.0, 0.0, 0.0), None, now) {
            return false;
        }
        if let Some(item) = self.items.last_mut() {
            item.velocity = velocity;
        }
        true
    }

    /// **What came out of a chest, a body or a kiln**: spawned whatever the
    /// cap says, making room the way the world's drops do and going past the
    /// cap when there is none to make. Those are things somebody owned and
    /// put away, and a cap that deleted them was a way to delete another
    /// player's chest -- fill the ground, then break it. Bounded only by
    /// `HARD_CEILING`.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_kept(
        &mut self,
        block: BlockId,
        count: u32,
        damage: u32,
        at: (f64, f64, f64),
        direction: (f32, f32, f32),
        now: Instant,
    ) -> bool {
        if count == 0 {
            return false;
        }
        if self.items.len() >= MAX_ITEMS && !self.make_room() && self.items.len() >= HARD_CEILING {
            return false;
        }
        self.push(block, count, damage, at, direction, None, now, true);
        true
    }

    /// How many drops `player`'s hand has on the ground.
    fn thrown_by(&self, player: u64) -> usize {
        self.items.iter().filter(|item| item.dropped_by == Some(player) && item.count > 0).count()
    }

    /// Takes the oldest thing a player threw off the ground, or failing that
    /// the oldest of the world's own litter, to make room for a drop that
    /// matters more. Never a chest's contents. False when nothing could go.
    fn make_room(&mut self) -> bool {
        let oldest = |items: &[Item], thrown: bool| {
            items
                .iter()
                .enumerate()
                .filter(|(_, item)| !item.kept && item.dropped_by.is_some() == thrown)
                .min_by_key(|(_, item)| item.spawned_at)
                .map(|(index, _)| index)
        };
        match oldest(&self.items, true).or_else(|| oldest(&self.items, false)) {
            Some(index) => {
                self.items.remove(index);
                self.expired += 1;
                true
            }
            None => false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        block: BlockId,
        count: u32,
        damage: u32,
        at: (f64, f64, f64),
        direction: (f32, f32, f32),
        dropped_by: Option<u64>,
        now: Instant,
        kept: bool,
    ) {
        self.next_ordinal += 1;
        self.spawned += 1;
        let id = entity_id(EntitySource::Item, self.next_ordinal);
        RECORDING.with(|recording| {
            if let Some(ids) = recording.borrow_mut().as_mut() {
                ids.push(id);
            }
        });
        self.items.push(Item {
            id,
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
            resting: false,
            on_item: false,
            travelled: 0.0,
            snagged: false,
            kept,
        });
    }

    /// Offers the stacks `ids` to `take` -- which is handed the block, how
    /// many and how worn, and answers how many it took -- and takes those off
    /// the ground. Answers what went, block by block. The ids are what
    /// [`spawned_by_this_thread`] recorded around one drop.
    ///
    /// **By id, not by "everything since a mark".** It was a mark, and the
    /// ground is everybody's: a stone thrown by another player, or a chest
    /// spilled across the world, in the instant between the mark and the
    /// gathering went into the reaper's pack with the wheat.
    ///
    /// **What a reaped field is gathered by** (`crate::harvest_into_the_pack`):
    /// the harvest is spawned exactly as any broken plant's drop is -- the
    /// pot's yield, the seed it carries, the grub in the stalks, all of it
    /// the one function's answer (`spawn_block_drop`) -- and the reaper's
    /// hand takes what the pack has room for before it has touched the
    /// ground. Rejected: **a second copy of the drop table that answers into
    /// a pack.** `spawn_block_drop` is forty rules long and every one of
    /// them was a bug once; two copies would be two answers about what a
    /// sheaf of wheat gives.
    pub fn take_these(&mut self, ids: &[EntityId], mut take: impl FnMut(BlockId, u32, u32) -> u32) -> Vec<(BlockId, u32)> {
        let mut taken = Vec::new();
        for item in self.items.iter_mut() {
            if item.count == 0 || !ids.contains(&item.id) {
                continue;
            }
            let took = take(item.block, item.count, item.damage).min(item.count);
            if took > 0 {
                item.count -= took;
                self.collected += 1;
                taken.push((item.block, took));
            }
        }
        self.items.retain(|item| item.count > 0);
        taken
    }

    /// **A hand reaching for one thing on the ground**: the drop `id`, if it
    /// is still lying there, offered to `take` as `take_spawned_since` offers
    /// a harvest. Whatever does not fit stays where it lay. `None` for a
    /// drop that is gone -- somebody else's hand got there first, or it
    /// expired between the look and the reach.
    pub fn pick_up(&mut self, id: EntityId, take: impl FnOnce(BlockId, u32, u32) -> u32) -> Option<Taken> {
        let index = self.items.iter().position(|item| item.id == id && item.count > 0)?;
        let item = &mut self.items[index];
        let took = take(item.block, item.count, item.damage).min(item.count);
        let taken = Taken { block: item.block, count: took, at: item.position };
        item.count -= took;
        if took > 0 {
            self.collected += 1;
        }
        if item.count == 0 {
            self.items.remove(index);
        }
        Some(taken)
    }

    /// Where the drop `id` is lying, if it is.
    pub fn position_of(&self, id: EntityId) -> Option<(f64, f64, f64)> {
        self.items.iter().find(|item| item.id == id).map(|item| item.position)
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
        let mut heap = Heap::new(&self.items);
        for index in 0..self.items.len() {
            let item = &mut self.items[index];
            // **Nothing moves where the world is not there.** A drop lying in
            // a chunk the server has not got in memory -- the far end of a
            // world just loaded from disk, before anybody has walked back to
            // it -- found no ground under it and fell, for ever, through
            // ground that had not been read yet.
            if world.cached(ChunkPos::from_global(item.position.0.floor() as i32, item.position.2.floor() as i32).0).is_none() {
                continue;
            }
            step_one(item, world, dt, wind, &heap, index);
            item.position.0 = wrap.wrap(item.position.0, primitive_shared::wrap::Row::of(item.position.2));
            any_moving |= !item.resting;
            heap.update(index, &self.items[index]);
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
    }

    /// Destroys every stack within `radius` of a point and says how many
    /// stacks went.
    ///
    /// **Destroys, not collects.** The counterpart of `pick_up`: the two do
    /// opposite things to a player's afternoon. Added for
    /// `ItemsApi::clear_near`, which is the tidy-up a mod does after a fight
    /// rather than a way to take loot. Not on any hot path: nothing in the
    /// game calls this.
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
        (before - self.items.len()) as u32
    }

    /// Changes *what* each stack is, without touching where it is.
    ///
    /// `rewrite` is shown every item and answers the block it should
    /// now be, or `None` to leave it. Answers how many changed. Exists
    /// for the rot pass (`logic::rot`), which ages the meat lying in
    /// the grass by the same clock as the meat in a pack -- a drop that
    /// kept for ever would make the ground the best larder in the game.
    ///
    /// Deliberately **not** an `iter_mut` over the items: a caller handed
    /// `&mut Item` could move one, and where a drop lies is the step's to
    /// say -- the heap is built from it. The block is a fact a rot pass may
    /// change; the place is not.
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
            // A stack still in the air takes no part: there is nothing for
            // it to pile onto yet.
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

    /// Takes up to `count` of what `wanted` accepts out of the stacks lying
    /// in one block cell, and answers how many it took.
    ///
    /// **What a firepit is laid from** (`primitive_shared::pit`):
    /// TerraFirmaCraft's fire is three sticks and a log *thrown on the
    /// ground* and struck, and the ground is this store. Taken only
    /// together -- the server counts first with `count_lying_in` and takes
    /// only when all of it is there -- so a strike short of a log costs
    /// nothing.
    pub fn take_lying_in(&mut self, cell: (i32, i32, i32), mut wanted: impl FnMut(BlockId) -> bool, count: u32) -> u32 {
        // Only what has come to rest in that cell: a stick still in the air
        // over a fire is not yet laid in it.
        let mut taken = 0;
        for item in self.items.iter_mut() {
            if taken == count {
                break;
            }
            if !lies_in(item.position, cell) || item.count == 0 || !wanted(item.block) {
                continue;
            }
            let take = item.count.min(count - taken);
            item.count -= take;
            taken += take;
        }
        if taken > 0 {
            self.items.retain(|item| item.count > 0);
        }
        taken
    }

    /// How many of what `wanted` accepts are lying in a cell (`lies_in`).
    pub fn count_lying_in(&self, cell: (i32, i32, i32), wanted: impl Fn(BlockId) -> bool) -> u32 {
        self.items
            .iter()
            .filter(|item| wanted(item.block) && lies_in(item.position, cell))
            .map(|item| item.count)
            .sum()
    }

    fn save_path(dir: &Path) -> PathBuf {
        dir.join("items.bin")
    }

    /// **Writes everything lying on the ground**, atomically, the way the
    /// fires are written: what each thing is, how many, how worn, where it
    /// lies, and **how long it has lain** -- an age rather than a time,
    /// because an `Instant` means nothing to the next process, and an age
    /// carried over is a five-minute clock that goes on where it stopped
    /// instead of starting again at every launch.
    ///
    /// Every save, with no dirty flag, for the herd's reason: a tumbleweed
    /// rolls every tick, and the file is a few thousand records at most
    /// (`MAX_ITEMS`).
    pub fn save(&self, dir: &Path, now: Instant) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let items: Vec<SavedItem> = self
            .items
            .iter()
            .filter(|item| item.count > 0)
            .map(|item| SavedItem {
                block: item.block,
                count: item.count,
                damage: item.damage,
                at: item.position,
                age_ms: u64::try_from(now.saturating_duration_since(item.spawned_at).as_millis()).unwrap_or(u64::MAX),
                dropped_by: item.dropped_by,
                on_item: item.on_item,
            })
            .collect();
        let count = items.len();
        let bytes = bincode::serialize(&ItemsFile { version: ITEMS_FILE_VERSION, items })
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = Self::save_path(dir);
        crate::stores::put(&final_path, &bytes)?;
        Ok(count)
    }

    /// Reads them back, each as old as it was when it was written, lying
    /// where it lay -- still, so a heap does not fall through ground that
    /// is not loaded yet (`step`).
    ///
    /// **A missing, unreadable or newer file is an empty ground**, the
    /// fires' bargain: losing the litter is a nuisance and refusing to start
    /// is a world nobody can play. Records of a block this build does not
    /// know -- a world saved by a newer one -- are passed over one by one,
    /// and the rest come back.
    pub fn load(&mut self, dir: &Path, now: Instant) -> std::io::Result<usize> {
        let bytes = match std::fs::read(Self::save_path(dir)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let Some(file) = ItemsFile::read(&bytes) else {
            return Ok(0);
        };
        let mut loaded = 0;
        for saved in file.items {
            if !primitive_shared::types::is_known_block(saved.block) || saved.count == 0 {
                continue;
            }
            if ![saved.at.0, saved.at.1, saved.at.2].iter().all(|v| v.is_finite()) {
                continue;
            }
            let age = Duration::from_millis(saved.age_ms);
            // A drop that was already as old as a drop gets is not brought
            // back to expire on the first tick.
            let Some(spawned_at) = now.checked_sub(age) else { continue };
            // Pushed past the caps, not spawned through them: everything in
            // the file was on the ground by the rules when it was written,
            // chests' contents over the cap among it -- and a load that made
            // room would be a restart deleting the oldest stones.
            if self.items.len() >= HARD_CEILING {
                break;
            }
            self.push(saved.block, saved.count, saved.damage, saved.at, (0.0, 0.0, 0.0), saved.dropped_by, spawned_at, false);
            let item = self.items.last_mut().expect("just spawned");
            item.velocity = (0.0, 0.0, 0.0);
            item.resting = true;
            item.on_item = saved.on_item;
            loaded += 1;
        }
        Ok(loaded)
    }
}

/// The version `items.bin` is written at. See `ItemsFile::read`.
const ITEMS_FILE_VERSION: u32 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
struct ItemsFile {
    version: u32,
    items: Vec<SavedItem>,
}

/// One thing lying on the ground, as `items.bin` holds it.
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedItem {
    block: BlockId,
    count: u32,
    damage: u32,
    at: (f64, f64, f64),
    /// How long it had lain when it was written, in milliseconds.
    age_ms: u64,
    dropped_by: Option<u64>,
    on_item: bool,
}

impl ItemsFile {
    /// The file, if this build can read it.
    ///
    /// **The version first, on its own**, and only then the records: bincode
    /// is not self-describing, so a record that grows a field is a different
    /// file, and reading a newer one as this one would turn its bytes into
    /// nonsense rather than into an error. A version this build was not
    /// written for is an empty ground; a version it was is read as that
    /// version -- which is where a second one goes, the day there is one,
    /// beside the first, converted on the way in.
    fn read(bytes: &[u8]) -> Option<ItemsFile> {
        let version: u32 = bincode::deserialize(bytes.get(..4)?).ok()?;
        match version {
            ITEMS_FILE_VERSION => bincode::deserialize(bytes).ok(),
            _ => None,
        }
    }
}

// See `pit::lies_in`: one answer for the server that takes a firepit's
// makings and the client that decides whether flint is a strike.
use primitive_shared::pit::lies_in;

fn step_one(item: &mut Item, world: &World, dt: f32, wind: (f32, f32), heap: &Heap, me: usize) {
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
        // ...and a thing lying on another thing is held up by it for as long
        // as it is there: the stone taken from under an apple lets the apple
        // down onto the grass. Asked only of the second layer, so the ground
        // floor of a heap costs what a field of drops always cost.
        let held = supported(world, item.position)
            || (item.on_item && heap.under(me, (item.position.0, item.position.1 - 0.05, item.position.2), f64::from(footprint(item.block))).is_some());
        if held && !blocked(world, item.position) && !lifted {
            return;
        }
        item.resting = false;
        item.on_item = false;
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
        // **...and a lit torch thrown or dropped into it goes out**
        // (`types::doused_torch`): a fibre wad to the stick, a tarred one to
        // the torch unlit. Any of it under, not the middle: a torch floats
        // lying along the water, wad and all. It burnt on at the bottom of a
        // pool, the one light in the world water did nothing to.
        // The wear as the hand's would keep it (`Inventory::douse_torch`).
        if let Some(out) = primitive_shared::types::doused_torch(item.block) {
            item.damage = if primitive_shared::types::is_tarred_torch(out) { item.damage & primitive_shared::quality::WEAR_MASK } else { 0 };
            item.block = out;
        }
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

    // **Against what is lying still, as against a wall** (`Heap::beside`):
    // a stone thrown into a heap stops against its side. Only a move *into*
    // something: a drop that is already in one -- tipped out in the middle
    // of it -- has to be free to leave.
    let reach = f64::from(footprint(item.block));
    let into_the_heap = |at: (f64, f64, f64), from: (f64, f64, f64)| heap.beside(me, at, reach) && !heap.beside(me, from, reach);

    let try_x = (item.position.0 + step.0, item.position.1, item.position.2);
    if blocked(world, try_x) || into_the_heap(try_x, item.position) {
        item.velocity.0 = -item.velocity.0 * BOUNCE;
    } else {
        item.position = try_x;
    }

    let try_z = (item.position.0, item.position.1, item.position.2 + step.2);
    if blocked(world, try_z) || into_the_heap(try_z, item.position) {
        item.velocity.2 = -item.velocity.2 * BOUNCE;
    } else {
        item.position = try_z;
    }

    let try_y = (item.position.0, item.position.1 + step.1, item.position.2);
    // **Coming down onto something lying still** (`Heap::under`), when that
    // is higher than whatever the world has there: it is what this drop
    // meets first.
    let world_top = overlap_top(world, try_y);
    let on_a_drop = (item.velocity.1 <= 0.0)
        .then(|| heap.under(me, try_y, reach))
        .flatten()
        .filter(|other| world_top.is_none_or(|top| other.at.1 + f64::from(HALF) >= top));
    if let Some(other) = on_a_drop {
        let top = other.at.1 + f64::from(HALF);
        item.position.1 = top + f64::from(HALF);
        // **It stays up only on a block, and only with its middle over
        // it** -- the way a stone balances on a stone and an apple dropped
        // on the edge of one rolls off. Anything else finds a place beside
        // it (`settle`).
        let over = (item.position.0 - other.at.0).abs() < other.reach && (item.position.2 - other.at.2).abs() < other.reach;
        if other.bears && over {
            if item.velocity.1 < -3.0 {
                // On a drop, not a floor: turf's numbers.
                come_down(item, primitive_shared::types::BLOCK_DIRT, true);
            } else if heap.beside(me, item.position, reach) {
                // On the block, but inside the thing already on it.
                settle(item, world, heap, me, ground_under(world, item.position).unwrap_or(item.position));
            } else {
                item.velocity = (0.0, 0.0, 0.0);
                item.resting = true;
                item.on_item = true;
            }
        } else {
            settle(item, world, heap, me, ground_under(world, item.position).unwrap_or(item.position));
        }
    } else if let Some(top) = world_top {
        if item.velocity.1 <= 0.0 {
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
            let hard = item.velocity.1 < -3.0;
            // **The blow that stops the fall takes speed off its run with
            // it**, and a bounce's blow is the fall and the rise again. On a
            // slide this is the whole of the friction: every tick of it the
            // fall is one tick of gravity, and the ground's grip times that
            // is the Coulomb drag of a sliding thing (`landing::Landing::grip`). A
            // second scrub for being on the ground counted it twice, and a
            // run of five blocks a second stopped in a seventh of a block.
            //
            // **Friction is what the ground does, and it used to be done by
            // the air.** A drag ran every tick, flying included, at
            // ninety-eight per cent of the horizontal speed per second -- so
            // a throw arrived at the ground with eighteen per cent of what
            // it left with, and a gentle lob became a drop at the player's
            // feet, just past the bottom of the frame ("выкидываю предметы --
            // их не видно"). Nothing here touches a thing in the air.
            let under = (item.position.0.floor() as i32, (top - 1e-3).floor() as i32, item.position.2.floor() as i32);
            let ground = world.cached_block(under.0, under.1, under.2).unwrap_or(primitive_shared::types::BLOCK_DIRT);
            come_down(item, ground, hard);
            if hard {
                // A real drop bounces once rather than stopping dead.
            } else if along_the_ground(item.velocity) > SLIDE_STOP {
                // **Down, and still going**: it slides, on the ground, and
                // the ground's grip below brings it to a stop where it
                // would. A heap it slides into stops it as a wall does
                // (`into_the_heap`), and it settles when it stops.
                item.velocity.1 = 0.0;
            } else if heap.beside(me, item.position, reach) {
                // **Down on the grass, but inside something already lying
                // there**: two things tipped out together reach the ground
                // in one tick, and only one of them can have the spot.
                settle(item, world, heap, me, item.position);
            } else {
                item.velocity = (0.0, 0.0, 0.0);
                item.resting = true;
                item.on_item = false;
            }
        } else {
            item.velocity.1 = 0.0; // clipped a ceiling
        }
    } else {
        item.position = try_y;
    }

}

/// **The blow of a thing coming down on `ground`** (`landing::landing`):
/// the grip times the blow off its run, and on a `hard` landing -- one that
/// bounces -- the run cut by the tumble and the fall turned round to the
/// rebound. A bounce's blow is the fall and the rise again.
///
/// The tumble only on a bounce: a soft landing is every tick of a slide, and
/// the tumble taken there would stop a rolling coconut in three ticks.
fn come_down(item: &mut Item, ground: BlockId, hard: bool) {
    let primitive_shared::landing::Landing { rebound, grip, tumble } = primitive_shared::landing::landing(item.block, ground);
    let blow = -item.velocity.1 * if hard { 1.0 + rebound } else { 1.0 };
    scrub(&mut item.velocity, grip * blow);
    if hard {
        item.velocity.0 *= tumble;
        item.velocity.2 *= tumble;
        item.velocity.1 *= -rebound;
    }
}

/// How fast a thing goes along the ground, in blocks a second.
fn along_the_ground(velocity: (f32, f32, f32)) -> f32 {
    (velocity.0 * velocity.0 + velocity.2 * velocity.2).sqrt()
}

/// Takes `speed` off a thing's run along the ground, down to nothing and
/// never past it: friction stops a slide, it never sends it back.
fn scrub(velocity: &mut (f32, f32, f32), speed: f32) {
    let run = along_the_ground(*velocity);
    if run <= 1e-6 {
        return;
    }
    let kept = (run - speed.max(0.0)).max(0.0) / run;
    velocity.0 *= kept;
    velocity.2 *= kept;
}

/// Whether a drop of half-width `reach` at `at` and `other` lying still
/// take up the same space: footprints overlapping, at the same height.
fn heap_overlaps(at: (f64, f64, f64), reach: f64, other: &Lying) -> bool {
    let across = reach + other.reach - 1e-3;
    (at.0 - other.at.0).abs() < across
        && (at.2 - other.at.2).abs() < across
        && (at.1 - other.at.1).abs() < f64::from(ITEM_SIZE) - 1e-3
}

/// **A place in the heap for a drop that cannot rest where it came down**
/// -- inside something already lying there, or on top of something that
/// will not bear it. Puts it at the nearest place that will have it and
/// lays it there; with none within `SPILL_REACH`, it lies where it came
/// down.
///
/// The places are tried outward from `down` (where it came down, at the
/// height of the ground there) in rings `SPILL_STEP` apart, round each ring
/// from an angle of the drop's own (`own_angle`), and the first that will
/// have it wins. A place will have it if it is
///
/// * **on the ground**, clear of the world's boxes, standing on the same
///   ground (`supported`) and clear of everything lying there -- side by
///   side; or
/// * **on a block lying on the ground** (`bears`), its middle over the
///   block's top and clear of everything lying at that height -- a little
///   on top; never on a thing that is itself on top (`LAYERS`);
///
/// and the way to it from `down` goes through nothing solid, so a heap
/// against a wall spreads along the wall and never through it.
///
/// Rejected: **a push, and let it slide.** It was the first shape: the
/// drop was given a speed away from what it came down on and moved there
/// the way it moves anywhere. Ten things tipped out together fall
/// together, land together and were pushed together -- off the first of
/// them, into each other again, and again, until a line of litter a block
/// and a half long ended in five things at one point. Sliding is right for
/// one thing; a heap is a dozen things deciding where to be in the same
/// instant, and that wants an answer, not a race. The answer is a few tenths
/// of a block from where the drop landed, which the client eases over like
/// any other step of it.
fn settle(item: &mut Item, world: &World, heap: &Heap, me: usize, down: (f64, f64, f64)) {
    let reach = f64::from(footprint(item.block));
    let size = f64::from(ITEM_SIZE);
    let clear_way = |to: (f64, f64, f64)| {
        let steps = (((to.0 - down.0).powi(2) + (to.2 - down.2).powi(2)).sqrt() / 0.1).ceil().max(1.0) as i32;
        (1..=steps).all(|k| {
            let t = f64::from(k) / f64::from(steps);
            !blocked(world, (down.0 + (to.0 - down.0) * t, down.1, down.2 + (to.2 - down.2) * t))
        })
    };
    let place = |at: (f64, f64, f64)| -> Option<((f64, f64, f64), bool)> {
        // On the ground, among the things lying on it.
        if !heap.beside(me, at, reach) {
            return (!blocked(world, at) && supported(world, at) && clear_way(at)).then_some((at, false));
        }
        // ...or on a block among them, if its middle is over one.
        let block = heap
            .near(me, at)
            .map(|(_, other)| other)
            .find(|other| other.bears && (other.at.1 - at.1).abs() < 0.01 && (at.0 - other.at.0).abs() < other.reach && (at.2 - other.at.2).abs() < other.reach)?;
        let up = (at.0, block.at.1 + size, at.2);
        (!heap.beside(me, up, reach) && !blocked(world, up) && clear_way(at)).then_some((up, true))
    };
    let mut ring = 0.0f64;
    while ring <= SPILL_REACH + 1e-9 {
        let around = if ring < 1e-9 { 1 } else { (std::f64::consts::TAU * ring / SPILL_STEP).ceil() as u32 };
        let start = own_angle(item.id);
        for k in 0..around {
            let angle = start + std::f64::consts::TAU * f64::from(k) / f64::from(around);
            let at = (down.0 + ring * angle.cos(), down.1, down.2 + ring * angle.sin());
            if let Some((at, on_item)) = place(at) {
                item.position = at;
                item.velocity = (0.0, 0.0, 0.0);
                item.resting = true;
                item.on_item = on_item;
                return;
            }
        }
        ring += SPILL_STEP;
    }
    item.position = down;
    item.velocity = (0.0, 0.0, 0.0);
    item.resting = true;
    item.on_item = false;
}

/// Where a drop at `at` would come to rest on the world, falling straight
/// down from there: the middle of its box on the highest surface under it,
/// within two blocks. For a drop that came down on something that would not
/// bear it, and has to find the ground beside it.
fn ground_under(world: &World, at: (f64, f64, f64)) -> Option<(f64, f64, f64)> {
    (0..=20).find_map(|k| {
        let probe = (at.0, at.1 - 0.1 * f64::from(k), at.2);
        overlap_top(world, probe).map(|top| (at.0, top + f64::from(HALF), at.2))
    })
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
