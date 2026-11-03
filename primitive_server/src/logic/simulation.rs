//! Where a mechanic that watches the world lives.
//!
//! ## What this is for
//!
//! Two of these run today -- sand falling and water flowing -- and the
//! first of them taught the shape the hard way: a queue of coordinates
//! to re-examine, a bounded amount of work per tick, and changes handed
//! back as data for the caller to broadcast. Water that flows, fire that
//! spreads, grass that creeps back over bare earth and crops that grow
//! are all the same shape with different rules, and every one of them
//! goes wrong in the same two ways if it is written afresh: it does
//! unbounded work on a tick when a player does something drastic, and it
//! reaches into the world from inside a lock the tick loop is already
//! holding.
//!
//! So the shape is written down once, here, and the next mechanic is a
//! `CellMechanic` and a `register` call rather than another hand-rolled
//! loop wired into the tick by hand.
//!
//! ## The contract, and why each half of it is there
//!
//! * **`on_block_changed` is a notification, not work.** It is called
//!   from the edit path, which is on a player's connection task and
//!   holds locks. Queue the cell; do not look at the world.
//! * **`step` is given a budget and must respect it.** A player
//!   hollowing out a desert queues thousands of cells, and a tick that
//!   drains all of them is a tick that takes a second. Draining slower
//!   is not a failure mode -- it is the design.
//! * **`step` returns changes rather than sending them.** The caller
//!   knows which players can see which chunk, how to batch a tick's
//!   worth of edits into one message, and what else has to happen to a
//!   cell that changed (a plant on top of it falls, sand under it is
//!   now unsupported). A mechanic that sent its own messages would have
//!   to know all of that too.
//!
//! ## What it deliberately is not
//!
//! It is not a scheduler with priorities, threads or ordering
//! guarantees. Mechanics are stepped in registration order, each with
//! its own share of the budget, on the tick thread. Anything cleverer
//! would be a guess about mechanics that do not exist yet, and the one
//! that does exist has never needed it.

use primitive_shared::protocol::BlockChange;

use crate::logic::falling::{BlockWorld, FallingBlocks};

/// How many cells a mechanic may examine in one tick, before the
/// per-mechanic share is worked out.
///
/// The falling-sand simulation ran at this figure alone for its whole
/// life, and it is a couple of cached block lookups per cell -- so this
/// is a budget that has been in production rather than a number picked
/// to look reasonable.
pub const DEFAULT_TICK_BUDGET: usize = 512;

/// A mechanic that watches cells and changes them.
///
/// Object-safe on purpose: the whole point is that the tick loop holds a
/// list of these without knowing what any of them are.
pub trait CellMechanic: Send {
    /// What to call this in `/stats` and in the log.
    fn name(&self) -> &'static str;

    /// A cell changed. Queue whatever that might affect; do not touch
    /// the world here (see the note above about locks).
    fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32);

    /// Do at most `budget` cells' worth of work and hand back what
    /// changed.
    fn step(&mut self, world: &dyn BlockWorld, dt: f32, budget: usize) -> Vec<BlockChange>;

    /// How much work is waiting. Reported in `/stats`, and the reason a
    /// growing queue is visible rather than mysterious.
    fn pending(&self) -> usize;

    /// What this mechanic has taken out of the world since it was last asked
    /// and the server has to put back as items: the handfuls running water
    /// carried off a heap (`water::Carried`). Nothing, for anything else.
    fn take_carried(&mut self) -> Vec<crate::logic::water::Carried> {
        Vec::new()
    }

    /// The hearths this mechanic has put under water since it was last asked
    /// (`water`'s, at the line `wildfire::EMBERS_EIGHTHS`), for the server to
    /// wet what is in them. Nothing, for anything else.
    fn take_drowned(&mut self) -> Vec<(i32, i32, i32)> {
        Vec::new()
    }

    /// Where the players are, so a mechanic whose queue is longer than its
    /// budget can spend the budget where somebody is looking (water's
    /// `nearest_first`). Told now and then rather than every tick: a
    /// player does not move far in a second. Ignored by default.
    fn near(&mut self, _players: &[(i32, i32, i32)]) {}

    /// One line for `/stats`. The queue length by default; a mechanic with
    /// more to say -- water's active cells and its slowest step -- says it.
    fn report(&mut self) -> String {
        format!("{}: {} cells queued", self.name(), self.pending())
    }
}

/// Every mechanic the server is running, stepped together.
#[derive(Default)]
pub struct Mechanics {
    mechanics: Vec<Box<dyn CellMechanic>>,
    budget: usize,
}

impl Mechanics {
    pub fn new() -> Self {
        Self {
            mechanics: Vec::new(),
            budget: DEFAULT_TICK_BUDGET,
        }
    }

    /// Adds a mechanic. Order is registration order, and nothing here
    /// depends on it.
    pub fn register(&mut self, mechanic: Box<dyn CellMechanic>) {
        self.mechanics.push(mechanic);
    }

    pub fn is_empty(&self) -> bool {
        self.mechanics.is_empty()
    }

    /// Everything every mechanic has carried off since the last call.
    pub fn take_carried(&mut self) -> Vec<crate::logic::water::Carried> {
        self.mechanics.iter_mut().flat_map(|m| m.take_carried()).collect()
    }

    /// Every hearth every mechanic has drowned since the last call.
    pub fn take_drowned(&mut self) -> Vec<(i32, i32, i32)> {
        self.mechanics.iter_mut().flat_map(|m| m.take_drowned()).collect()
    }

    /// Tells every mechanic where the players are. See `CellMechanic::near`.
    pub fn near(&mut self, players: &[(i32, i32, i32)]) {
        for mechanic in &mut self.mechanics {
            mechanic.near(players);
        }
    }

    /// Every mechanic's line for `/stats`.
    pub fn reports(&mut self) -> Vec<String> {
        self.mechanics.iter_mut().map(|m| m.report()).collect()
    }

    /// Names and queue lengths.
    pub fn pending(&self) -> Vec<(&'static str, usize)> {
        self.mechanics
            .iter()
            .map(|m| (m.name(), m.pending()))
            .collect()
    }

    /// Tells every mechanic that a cell changed.
    ///
    /// Broadcast rather than routed: which mechanics care about a cell
    /// of sand is the mechanics' business, and a router here would be a
    /// second place that has to know what each of them is watching.
    pub fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        for mechanic in &mut self.mechanics {
            mechanic.on_block_changed(gx, gy, gz);
        }
    }

    /// Steps everything, splitting the budget between them.
    ///
    /// An even split rather than a shared pool, because a shared pool is
    /// first-come-first-served: one mechanic with a long queue would
    /// starve every other one for as long as it took to drain, and the
    /// symptom -- "fire stops spreading while sand is falling" -- is the
    /// sort of thing that gets diagnosed as a bug in fire.
    pub fn step(&mut self, world: &dyn BlockWorld, dt: f32) -> Vec<BlockChange> {
        if self.mechanics.is_empty() {
            return Vec::new();
        }
        let share = (self.budget / self.mechanics.len()).max(1);
        let mut changes = Vec::new();
        for mechanic in &mut self.mechanics {
            changes.extend(mechanic.step(world, dt, share));
        }
        changes
    }
}

/// The worked example, and the one mechanic the game ships with.
///
/// Sand was written before this trait existed and needed nothing
/// changed to fit it, which is the strongest thing that can be said for
/// a shape: it was taken from the one implementation there was.
impl CellMechanic for FallingBlocks {
    fn name(&self) -> &'static str {
        "falling blocks"
    }

    fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        FallingBlocks::on_block_changed(self, gx, gy, gz);
    }

    fn step(&mut self, world: &dyn BlockWorld, dt: f32, budget: usize) -> Vec<BlockChange> {
        FallingBlocks::step_budgeted(self, world, dt, budget)
    }

    fn pending(&self) -> usize {
        FallingBlocks::pending(self)
    }
}

#[cfg(test)]
#[path = "simulation_tests.rs"]
mod tests;
