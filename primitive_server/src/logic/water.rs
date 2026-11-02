//! Water that flows.
//!
//! The rules are in `primitive_shared::fluid` and were written down
//! before this existed, for the reason that module gives: a client that
//! draws a surface at one height and a server that thinks the depth is
//! another produce a player swimming through a wall of water that is not
//! where it is drawn. This is the half that owns the world -- it looks
//! cells up, writes them back and reports what changed. It decides
//! nothing about *how much* water ends up where; `fluid::fall_transfer`
//! and `fluid::level_transfer` decide that, and they do it without a
//! world so they can be tested exhaustively.
//!
//! ## The shape
//!
//! A `CellMechanic` like any other (see `logic::simulation`): a queue of
//! coordinates to re-examine, a bounded number of them per pass, and
//! changes handed back for the caller to batch and broadcast. Sand
//! taught the shape; water is the second thing written to it.
//!
//! Two things it does that sand does not:
//!
//! * **It dedupes the queue.** Every cell that changes wakes nine
//!   neighbours, and a flowing front changes hundreds of cells a second
//!   -- so the same coordinate is offered dozens of times before it is
//!   ever looked at. Sand can afford the duplicates because a block edit
//!   wakes two cells; water cannot, and a queue full of the same dozen
//!   coordinates is a queue that is not draining.
//! * **It runs slower than the tick.** Not for the physics -- the rule
//!   is stepwise and has no timestep in it -- but because water that
//!   spreads a block every 50 ms crosses a valley faster than a player
//!   can walk out of it, and because a step that runs a fifth as often
//!   costs a fifth as much. See `FLOW_INTERVAL`.
//!
//! ## Push, not pull -- every change is a transfer
//!
//! **This header used to describe the opposite, and it was the most
//! expensive wrong comment in the file.** It said nothing here moved
//! water: that a cell worked out what depth it *ought* to be from its
//! neighbours and was written if that was not what it already held. That
//! is Minecraft's rule, it is the model this file had before water was
//! made finite, and it has not been the code below since -- `flow_one`
//! calls `fluid::fall_transfer` and `fluid::level_transfer`, both of
//! which answer "how much moves from here to there". The comment
//! survived the rewrite that took the rest of it out, along with a
//! section under it claiming water is not conserved and that a channel
//! cut from the sea does not lower it, which is the exact behaviour the
//! rewrite existed to remove (see `CHANGELOG.md`, "Вода стала
//! конечной", and `docs/player/GUIDE.md`). Left standing it is an invitation to
//! "restore" the recompute and take draining a pond out of the game
//! again, which is why it is written out here rather than deleted.
//!
//! What the code does: a cell is examined, and whatever it has to give
//! is *handed* to the cell below it or to the lower cells beside it.
//! What one loses another gains, to the eighth. A cell with nowhere to
//! send anything writes nothing, wakes nobody and leaves the queue for
//! good.
//!
//! ## A body of water is one thing
//!
//! There is a third movement here that is not in `fluid`, because it is
//! about the world rather than about two numbers: a cell that has just
//! given water away **draws on whatever is standing within reach of it**
//! -- along the water it is part of, up to `SEARCH_RANGE` cells, taking
//! the same half-difference a neighbour would have given it. See
//! `draw_on_the_body`.
//!
//! Without it the two neighbour rules are a diffusion, and a diffusion
//! is not what water looks like. News of a hole travels one cell a step
//! and half of it is lost at each one, so a lake whose bed is cut
//! through at a corner gives up the ring of cells around the cut and
//! then stops -- 120 eighths of 968 on the fixture in
//! `a_cut_at_the_edge_of_a_lake_drains_it_rather_than_seeping`, and
//! nothing moved again after that, ever. With it, 621 of the 968 leave.
//!
//! **What is deliberately *not* here** is the same idea with the trigger
//! at the other end -- a cell that has nothing to do looking for
//! somewhere shallower to push to. It reads like the same rule and it is
//! not: it can move water in a state the neighbour rules call rest, so
//! `wake` would have to reach `SEARCH_RANGE` in four directions instead
//! of one cell. The whole argument, with what the two ways of paying for
//! it were measured to cost, is on `level_one` -- which is how the wedge
//! that rule was wanted for is levelled now, from a trigger of its own.
//!
//! ## A sheet of water is level
//!
//! And a fourth, which also is not in `fluid` for the same reason: every
//! cell the flow writes goes on a list, and a couple of times a step one
//! of them has the whole connected sheet of water it is part of levelled
//! a little (`level_one`). The neighbour rules cannot split a difference
//! of one, so without it a channel stood as a wedge and two joined ponds
//! at two heights for ever. Its trigger is its own list rather than
//! `wake`, which is the whole reason it could be added without paying
//! what levelling at a distance was measured to cost.
//!
//! ## What conservation asks of the simulation, and how it is paid
//!
//! A rule that moves quantities around can fail to terminate, and that
//! is the whole risk of this model -- two cells trading the same eighth
//! at the tick rate is a shimmer on the surface, a packet and a remesh
//! per hand-over, and the world's edit overlay written on every one and
//! making the autosave rewrite `edits.bin` over a map that is not
//! changing. Both halves of `fluid::level_transfer` -- half the
//! difference, and only when the difference is at least two -- exist to
//! make that impossible, and the tests that say so are in both files:
//! `nothing_is_written_to_the_world_once_the_water_has_settled` here,
//! and `random_ground_comes_to_rest_where_the_rules_call_it_rest`, which
//! sweeps thirty-two random landscapes and checks a brute-force pass
//! finds no work left after the queue has drained.
//!
//! Two consequences worth knowing before editing:
//!
//! * **Still water stays still.** Equal neighbours trade nothing, so an
//!   undisturbed sea costs nothing at all: no writes, no packets, no
//!   overlay rows. It is earned from the rule rather than from a special
//!   case for full cells, which is better -- there is no case to
//!   remember to keep.
//! * **Water *is* conserved, and a full cell is not eternal.** Cut a
//!   channel from a pond and the pond goes down it and is gone. See the
//!   note in `fluid` for the whole argument.
//! * **Two exceptions, and only on the server** (`Water::soaking`). A
//!   film of an eighth or two the flow has left on open ground soaks
//!   away (`soaks_away`), so a pond let out over a meadow does not leave
//!   the meadow ankle-deep for ever; the rain is what puts water back.
//!   And **the sea is held at its level** (`is_the_sea`): this used to say
//!   the sea goes down like a pond, only spread too thin to see, and the
//!   spreading is exactly what a sheet walk of 256 cells cannot do -- a
//!   pit cut from the beach left a dimple a quarter of a block deep in
//!   the sea beside it for ever. `Water::new` conserves to the eighth and
//!   every test of conservation uses it.
//!
//! ## What a step may spend, and on what
//!
//! Nothing here walks a chunk. Water nobody has disturbed is on no list
//! and is never looked at; a step examines the flow's queue up to its
//! budget (`DEFAULT_TICK_BUDGET` cells), levels two sheets, and soaks the
//! films whose time is up. When the queue is longer than the budget the
//! cells nearest a player go first (`nearest_first`), with an eighth kept
//! for the oldest so far water slows rather than stops. What that costs in
//! the four places a player meets water -- the sea, a river, a breached
//! pond, the rain -- is measured in
//! `what_water_costs_in_the_four_places_a_player_meets_it`, and the live
//! figures are in the server's status line (`CellMechanic::report`).

use std::collections::{HashSet, VecDeque};

use primitive_shared::fluid;
use primitive_shared::held;
use primitive_shared::ice;
use primitive_shared::protocol::BlockChange;
use primitive_shared::season;
use primitive_shared::types::{
    blocks_the_sky, can_be_displaced_by_falling, is_air, is_liquid, BlockId, BLOCK_AIR, BLOCK_ICE, CHUNK_SIZE_Y,
};

use crate::logic::falling::BlockWorld;
use crate::logic::rng::Rng;
use crate::logic::simulation::CellMechanic;

/// How long between flow steps, in seconds.
///
/// A quarter of a second is five ticks at the stock rate, and it is the
/// number that decides how fast water moves: a step advances a front by
/// one cell, so this is four cells a second -- a brisk walk, slow enough
/// to run away from and fast enough that a channel fills while you are
/// still looking at it. It is the interval Minecraft uses too, and that
/// is a coincidence about the number rather than about the rule: what
/// moves here is a quantity and what moves there is a distance from a
/// source (see the header). A quarter of a second is simply how fast a
/// front should travel, whichever arithmetic is advancing it.
///
/// It is four fifths of the cost gone as well. The rule does not care
/// how often it is applied (there is no timestep in `fluid`), so the
/// only thing a per-tick step would buy is water that moves twenty cells
/// a second, which is the thing everyone regrets.
///
/// **Faster than a quarter now, and the player asked for it: "воду
/// сделай более текучей".** A front at four cells a second is slower
/// than a walk, so a channel dug from a river arrived behind the person
/// who dug it and a pond emptied at a pace nobody stands and watches.
/// At 0.15 it is between six and seven cells a second -- ahead of a
/// walk, still well short of the twenty a per-tick step would give, and
/// still a *front you can see travelling*, which is the thing this
/// number exists to keep.
///
/// What it costs is proportional and nothing else: the pass does the
/// same work per step and now takes five thirds as many steps, against
/// a budget that is already counted in cells per tick (`MAX_QUEUE` and
/// the mechanic's own allowance) rather than in seconds -- so a busy
/// lake spends its allowance sooner rather than spending more.
const FLOW_INTERVAL: f32 = 0.15;

/// How many flow steps between retries of the cells that stopped at the
/// edge of the loaded world. See `Water::stalled`.
///
/// Twenty is five seconds. Long enough that a border a hundred cells
/// long costs five hundred world reads a *second* at worst, which is
/// less than the drying pass this replaced ran at; short enough that a
/// player walking a chunk into view does not watch dry ground for long.
const RETRY_AFTER_STEPS: u32 = 20;

/// Hard cap on either queue, as for falling blocks: a pathological edit
/// pattern degrades into "some water is slow" rather than into unbounded
/// memory.
const MAX_QUEUE: usize = 64 * 1024;

/// How far a cell that has just given water away may look, along the
/// water it is part of, for something to take a share of.
///
/// **This is the number that turns spreading into flowing**, and it is
/// bought with reads. Falling and levelling only ever look at a
/// neighbour, so a disturbance travels one cell a step and half of it is
/// lost at each one: a lake whose bed is cut through at a corner gives
/// up the ring of cells around the cut and then stops for good. Measured
/// on `a_cut_at_the_edge_of_a_lake_drains_it_rather_than_seeping`, 120
/// of 968 eighths left such a lake, and after that nothing moved again.
///
/// The search is breadth-first through *water*, so what it finds is part
/// of the same body, and it costs at most one read per cell in a diamond
/// of this radius -- 41 cells at four, 85 at six, 145 at eight. What
/// that buys, against what the reference spill pays for it:
///
/// | range | eighths the cut takes, of 968 | spill: ticks, reads |
/// |---|---|---|
/// | no search at all | 120 | 475, 16,999 |
/// | 2 | 223 | 390, 18,160 |
/// | 4 | 480 | 390, 21,434 |
/// | 6 | 621 | 410, 23,759 |
/// | 8 | 697 | 410, 24,000 |
///
/// Eight drains a little more for almost no extra reads *on that
/// fixture*, and six is taken anyway, because the number the fixture
/// does not show is the worst case: `budget` counts cells and not reads,
/// so a tick that examines its whole allowance of five hundred cells,
/// every one of them having just given water away, walks 85 cells per
/// search at six and 145 at eight. Doubling the worst tick in the game
/// to drain a test lake a tenth faster is not a trade worth making.
const SEARCH_RANGE: i32 = 6;

/// How many sheets `level_one` levels a flow step, and the most cells one
/// sheet may be.
///
/// **Two sheets of 256 cells** is a worst case of a few thousand reads a
/// step (three a cell to find its floor and its lid, and one for each dry
/// or solid cell round the edge) -- 2,447 was the worst step measured on
/// the reference spill, against 413 for the flow alone, and a flow step
/// examining its whole budget of cells can walk eighty-five apiece. Paid
/// only while the flow has written something not yet found level; still
/// water is never on the list. A sheet bigger than 256 -- a lake
/// drained through a cut -- is levelled 256 cells at a time from whichever
/// cell comes up, and the overlapping pieces agree in the end, because each
/// pass lowers the same sum of squares whatever piece it is given.
const SHEETS_PER_STEP: usize = 2;
const SHEET_MAX: usize = 256;

/// How many cells of the unlevelled list a step may look at to find its
/// `SHEETS_PER_STEP` -- most of them, in a flood, are still running and go
/// to the back.
const SHEET_LOOKS: usize = 32;

/// How long a film of water the flow has left on open ground stands before
/// it soaks away, in seconds.
///
/// **Twenty, and not a spill's minute and a half** (`SPILL_DRIES_SECONDS`),
/// because a film goes from its edges in: a one soaks, the two beside it
/// levels into the hole and leaves two ones, and *those* wait their own
/// time. At ninety a drained pond eleven cells across was still shining
/// after six minutes, a ring every minute and a half
/// (`a_pond_drained_through_its_bed_leaves_a_film_that_soaks_away`); at
/// twenty the bed is seen wet, then seen drying from the rim, and is dry in
/// a few minutes -- a puddle drying, rather than a puddle that is simply
/// gone one moment.
const SOAK_SECONDS: f32 = 20.0;

/// The deepest water that counts as a film: two eighths, soaked an eighth at
/// a time. See `soaks_away`.
const SOAKS_AT_OR_BELOW: u8 = 2;

/// The four cells beside one, in a fixed order.
const SIDES: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// The square round a search (`deeper_within_reach`), and how many words
/// of bits mark which of its cells the search has been to.
///
/// **A bitmap, where a list was scanned.** The search used to ask "seen
/// already?" by walking the list of cells it had seen, which is every cell
/// of an 85-cell diamond compared against up to 85 entries -- seven
/// thousand comparisons for one search, and a spill is nearly all cells
/// that search. Three words answer it in one shift. A `HashSet` would too,
/// at a hash a look and an allocation kept round; the square is small and
/// fixed, which is what a bitmap is for.
const SEARCH_SIDE: i32 = 2 * SEARCH_RANGE + 1;
const SEARCH_WORDS: usize = ((SEARCH_SIDE * SEARCH_SIDE) as usize).div_ceil(64);

/// The part of a step's budget kept for the oldest waiting cells when the
/// queue is longer than the budget and the nearest go first
/// (`nearest_first`): an eighth. See that function for why any is kept.
const OLDEST_SHARE: usize = 8;

type Cell = (i32, i32, i32);

#[derive(Default)]
pub struct Water {
    queue: VecDeque<Cell>,
    /// Exactly the contents of `queue`. See the note above on why water
    /// needs this and sand does not.
    queued: HashSet<Cell>,
    /// Seconds since the last flow step, so the mechanic can run slower
    /// than the tick that drives it.
    since_step: f32,
    /// Everything the flow reached and the loaded world could not
    /// answer for.
    ///
    /// **The one thing the rules cannot answer on their own.** A cell
    /// whose neighbour is in a chunk nobody has generated is a cell
    /// whose answer depends on terrain that does not exist yet, so it is
    /// left alone -- and then it is dropped from the queue, and nothing
    /// ever tells this mechanic that the chunk beyond has since loaded.
    /// What a player saw was a wall of water standing along a straight
    /// line they could not account for.
    ///
    /// **Two kinds of cell get here, and missing the second one left
    /// half the bug in place.**
    ///
    /// * A cell of *water* that could not see past its own border. This
    ///   is the shoreline: the sea is loaded, the land beyond it is not,
    ///   and what has to be looked at again when the chunk lands is what
    ///   is beyond the cell.
    /// * A cell that **was not loaded at all** when the front arrived at
    ///   it. This is a flood that was running with everything loaded
    ///   when the player walked off and the server evicted the ground in
    ///   front of it. The queued cells in the evicted chunk read as
    ///   `None` and used to be dropped -- and nothing else was holding
    ///   the front, because the last loaded cell had already been
    ///   examined, had seen four loaded neighbours, and had left the
    ///   queue. Same symptom as the first case, opposite cause, and only
    ///   the first case was covered.
    ///
    /// Kept in insertion order, and retried rarely (`RETRY_AFTER_STEPS`)
    /// rather than watched for. The alternative -- a `chunk_loaded`
    /// notification on `CellMechanic`, plumbed from the loader and
    /// indexed by chunk -- is strictly better and is three files away
    /// from here; this costs ninety-two world reads a second on a
    /// thirty-cell front that never loads (measured -- see
    /// `a_border_that_never_loads_costs_what_it_was_measured_to_cost`),
    /// which is less than the drying pass it replaces cost, and it is
    /// entirely inside this file.
    ///
    /// A cell whose chunk has still not come back is put back on the
    /// list rather than forgotten. Five seconds of patience is not
    /// patience: a player who leaves a flood running and returns a
    /// minute later is the ordinary case.
    stalled: VecDeque<Cell>,
    stalled_set: HashSet<Cell>,
    /// Flow steps since the last retry pass.
    steps_since_retry: u32,
    /// Scratch for `deeper_within_reach`: the cells the search has
    /// looked at, and how far each one is.
    ///
    /// Kept on the struct rather than made afresh, because the search
    /// runs inside the per-cell loop and a `Vec` allocated and dropped a
    /// few hundred times a step is a measurable cost for something that
    /// never holds more than a few dozen entries. Never read between
    /// calls; it is cleared on entry.
    search: Vec<(Cell, i32, BlockId)>,
    /// Cells the flow has written, waiting to have the sheet of water they
    /// are part of levelled. See `level_one`.
    ///
    /// `unlevelled_set` is the truth and the deque only an order: a sheet
    /// levelled from one cell takes every other cell of it off the set, and
    /// the entries left behind in the deque are skipped when they come up.
    unlevelled: VecDeque<Cell>,
    unlevelled_set: HashSet<Cell>,
    /// Scratch for `level_one`, for the reason `search` is kept.
    sheet: Vec<Cell>,
    sheet_seen: HashSet<Cell>,
    sheet_depths: Vec<u8>,
    /// The floor under each of those levels (`held::floor`): nought for
    /// water, the top of a half-dug floor or a lip for the water over one.
    /// `sheet_depths` are *levels*, and what a cell is written back with is
    /// its level less its floor.
    sheet_floors: Vec<u8>,
    /// What those depths were before `fluid::level_sheet` moved anything,
    /// so the writes can be narrowed to the cells that actually changed.
    ///
    /// Kept here rather than cloned per call for the reason `search` is
    /// kept: `level_one` runs a few times a step and every spill in the
    /// game pays for it, and a `Vec` of up to `SHEET_MAX` bytes allocated
    /// and dropped that often is a cost for something that is never read
    /// between calls.
    sheet_before: Vec<u8>,
    /// Whether a thin film the flow leaves behind soaks away. Off in `new`,
    /// which every test of conservation builds on; on in `soaking`, which
    /// is what the server runs. See `SOAK_SECONDS`.
    soaks: bool,
    /// `SHEETS_PER_STEP`, as a field so the cost of levelling can be
    /// measured against the flow alone in one binary
    /// (`the_reference_spill_timed`). Nothing else sets it.
    sheets_per_step: usize,
    /// Seconds of flow steps so far: the clock `thin` is timed by.
    clock: f32,
    /// Films the flow has written, and the `clock` at which each is looked
    /// at again to see if it is still a film. In that order, because every
    /// one waits the same `SOAK_SECONDS`.
    thin: VecDeque<(Cell, f32)>,
    thin_set: HashSet<Cell>,
    /// Handfuls running water has taken off a heap since the server last
    /// asked ([`CellMechanic::take_carried`]), to go downstream as items.
    carried: Vec<Carried>,
    /// The height of the sea's surface, where open water joined to the sea
    /// is held full (`level_one`, "the water table"). `None` in `new`,
    /// which every test of conservation builds on; the generator's
    /// `SEA_LEVEL` in `soaking`, which is what the server runs.
    sea_level: Option<i32>,
    /// Where the players are, as the tick loop last said
    /// ([`CellMechanic::near`]). Only read when the queue is longer than
    /// the step's budget: see `nearest_first`.
    near: Vec<Cell>,
    /// Scratch for `nearest_first`, for the reason `search` is kept.
    order: Vec<(u32, u32)>,
    order_cells: Vec<Cell>,
    /// What the flow has done since the server last asked
    /// ([`CellMechanic::report`]): flow steps, cells examined, and the
    /// slowest step in microseconds. The status command reads it.
    since_report: (u32, u64, u128),
}

/// **A heap running water has taken**: where it was, what it was, and which
/// way the water was going, for the server to put in the stream as the
/// handfuls it was made of. **Or the stick of a torch the water lifted off
/// its wall** (`douse_round`), `BLOCK_TORCH_SPENT` itself, put in the water
/// as one stick. This module has no items and no `Context`; the
/// flow says what it took and the caller spawns it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Carried {
    pub at: Cell,
    pub block: BlockId,
    /// Blocks a second along x and z (`fluid::running_velocity`).
    pub velocity: (f32, f32),
}

impl Water {
    /// Water that is conserved to the eighth: nothing made, nothing lost.
    pub fn new() -> Self {
        Self { sheets_per_step: SHEETS_PER_STEP, ..Self::default() }
    }

    /// Water as the server runs it: conserved, except that a film of one
    /// eighth the flow has left on open ground soaks away after
    /// `SOAK_SECONDS`. See `soaks_away`.
    pub fn soaking() -> Self {
        Self { soaks: true, sea_level: Some(primitive_shared::worldgen::SEA_LEVEL), ..Self::new() }
    }

    /// Work still to do: cells to flow, and sheets to level. Not the films
    /// waiting to soak away, which are on a clock rather than a queue --
    /// the way a spill is (`Spills`).
    pub fn pending(&self) -> usize {
        self.queue.len() + self.unlevelled_set.len()
    }

    /// Queue a cell, unless it is outside the world or already waiting.
    fn push(&mut self, (x, y, z): Cell) {
        if y < 0 || y >= CHUNK_SIZE_Y as i32 || self.queue.len() >= MAX_QUEUE {
            return;
        }
        if self.queued.insert((x, y, z)) {
            self.queue.push_back((x, y, z));
        }
    }

    /// Every cell whose water could have been changed by water arriving
    /// at or leaving `p`.
    ///
    /// **This is the exact inverse of what an update reads**, and it is
    /// written out rather than approximated because a missing entry here
    /// is water that stops one cell short of where the rules say it goes
    /// and stays there until something else nearby is disturbed.
    ///
    /// An update of a cell `c` *decides* from `c`, the cell **below**
    /// `c`, and the four **beside** it. That is all: six cells, and the
    /// whole rule is "fall if there is room down there, otherwise level
    /// with whoever is lower".
    ///
    /// **It reads further than it decides, and the difference is the
    /// point.** `draw_on_the_body` walks a diamond of `SEARCH_RANGE`
    /// looking for somewhere to take a share of, so an update can touch
    /// eighty-five cells -- and this still wakes six, on purpose. What
    /// unlocks that search is not anything about the far cells: it is
    /// that *this* cell has just given water away, which is a fact about
    /// `c` and its six. So the fact still travels one cell a step,
    /// exactly as it did, and only the water travels further. Get that
    /// backwards -- write a rule whose *trigger* is a distant cell's
    /// depth -- and this list has to grow to the whole diamond; there is
    /// a note on `level_one` about what that was measured to cost when it
    /// was tried, and what levels a sheet instead.
    ///
    /// Turning it round, a change at `p` matters to:
    ///
    /// * the four cells **beside** `p`, which level against it;
    /// * the cell **above** `p`, which reads `p` as its floor -- new
    ///   under this model, and the reason a waterfall whose foot drains
    ///   away starts running again instead of standing there with
    ///   somewhere to go and no reason to look;
    /// * the cell **below** `p`, which is how water keeps falling: `p`
    ///   drops into it, `set` wakes `p`'s below, and that cell takes its
    ///   own turn and drops further.
    ///
    /// Six cells, and the count is worth guarding. **The old model woke
    /// four more** -- the ones beside the cell under `p` -- because a
    /// cell's depth there depended on whether each *neighbour* had a
    /// floor. Nothing reads that any more: when the cell below actually
    /// changes, `set` is called on it and wakes its own neighbours
    /// itself. Dropping the group was measured on the reference spill at
    /// 20,144 reads before and 16,999 after, with the same ticks, the
    /// same writes, and the random-ground sweep still agreeing that the
    /// queue leaves nothing undone.
    ///
    /// `p` itself is absent too, and only from here. What decides `p`'s
    /// own depth is what is beside and above it, and writing `p` changes
    /// none of that -- so re-offering it would be ten world reads to
    /// write nothing. A *block* edit at `p` is a different matter and
    /// `on_block_changed` queues it.
    ///
    /// The "below each of the four" group is absent as well, and for a
    /// reason rather than by omission: that read asks whether there is a
    /// *floor* there, and a floor is terrain. Water is never a floor and
    /// neither is air, so nothing this mechanic writes can change the
    /// answer. A block edit can, and `on_block_changed` adds it.
    fn wake(&mut self, (x, y, z): Cell) {
        for (dx, dz) in SIDES {
            self.push((x + dx, y, z + dz));
        }
        self.push((x, y - 1, z));
        // **And the cell above, which the old model never needed.**
        // Depth used to be computed from below and beside, so a cell
        // losing water told nobody overhead. Now that water is moved, a
        // cell that has just made room is exactly the cell the one above
        // it can fall into -- and a waterfall whose foot drains away
        // would otherwise stand there with somewhere to go and no reason
        // to look.
        self.push((x, y + 1, z));
    }

    /// Can water be in this cell at all?
    ///
    /// The same list that decides what falling sand buries: air, water,
    /// and the things that stand in a cell without filling it. A tuft of
    /// grass does not hold back a flood.
    fn holds_water(block: BlockId) -> bool {
        // **But not a torch on a wall** (`wildfire::doused`): it is a tuft to
        // falling sand, and to water it was one too -- the first eighth of a
        // flood wrote itself over the torch, and the stick went nowhere. It
        // keeps its cell until the water round it reaches the wad, and then
        // floats off (`douse_round`), which opens the cell to the flood.
        can_be_displaced_by_falling(block) && !primitive_shared::types::is_wall_torch(block)
    }

    /// **Can water be in this cell, in this world**: anything `holds_water`
    /// says, and a block that keeps water beside itself (`held`) -- a hollow
    /// log -- where the world keeps that water (`BlockWorld::keeps_held`).
    /// Where it does not, a holder is a wall, and no eighth is ever handed to
    /// a layer that would lose it.
    fn takes_water(world: &dyn BlockWorld, block: BlockId) -> bool {
        Self::holds_water(block) || (held::holds(block) && world.keeps_held())
    }

    /// How much water a cell holds, in eighths: its own depth, or for a
    /// holder the level it holds beside its block (`held::water_in`).
    fn water_of(world: &dyn BlockWorld, (x, y, z): Cell, block: BlockId) -> u8 {
        if held::holds(block) {
            if world.keeps_held() {
                held::water_in(block, world.held(x, y, z).unwrap_or(0))
            } else {
                0
            }
        } else {
            fluid::depth(block)
        }
    }

    /// **How much more water this cell has room for**, in eighths: what is
    /// left of its [`held::capacity`] -- the whole cell for water and air,
    /// what is over its top for a half-dug floor or a lip.
    fn room_in(block: BlockId, water: u8) -> u8 {
        held::capacity(block).saturating_sub(water)
    }

    /// **What one cell hands the cell beside it**, given the two blocks and
    /// the water in each: half the difference of their *levels*
    /// (`held::level`, `fluid::level_transfer`), never more than the giver
    /// holds or the taker has room for.
    ///
    /// By level and not by amount because the two are different numbers the
    /// moment a cell has a floor in it. A pond seven eighths deep beside a
    /// floor dug half way down holds seven against the floor's four: two
    /// eighths of it run in, and the floor's water stands at six, where the
    /// pond's does. Levelled by amount the pond would have poured in until
    /// the floor held three and a half -- water standing seven and a half
    /// eighths up the cell beside a pond at seven, higher than the water it
    /// came from. And the clamps are the floor's too: a lip holding one
    /// eighth over a top six up has a level of seven and one eighth to give,
    /// however low the cell beside it is.
    ///
    /// **And the first eighth over a sill** (`over_the_sill`): see there.
    fn sideways(from: BlockId, here: u8, to: BlockId, there: u8) -> u8 {
        let (high, low) = (held::level(from, here), held::level(to, there));
        let half = fluid::level_transfer(high, low);
        let moved = if half == 0 && Self::over_the_sill(from, here, to, there) { 1 } else { half };
        moved.min(here).min(Self::room_in(to, there))
    }

    /// **Does a cell of water one eighth above a dry floor beside it run
    /// over that floor anyway?** Water seven eighths deep beside a floor a
    /// quarter dug -- six eighths up -- is an eighth above it, and real water
    /// would be over it. [`fluid::level_transfer`] cannot split a difference
    /// of one, so under the levelling rule alone that floor stays dry beside
    /// the pond for ever: the very first quarter a digger takes off the cell
    /// at the water's edge, which is the cell "вода застревает и не
    /// дотекает" was about.
    ///
    /// So one eighth goes over a dry floor from water standing an eighth
    /// above it -- and only then: **into a holder that holds nothing, from a
    /// cell with no floor of its own.** Both halves are what keep it from
    /// shimmering. Moving one across a difference of one is a swap, and
    /// between two floors at one height it would be swapped straight back;
    /// with the giver floorless, the taker -- now holding water -- is never
    /// the empty floor the rule asks for on the way back, and the giver,
    /// having no floor, never is either. Every use of it fills an empty floor
    /// and a floor is emptied only by the levelling rule, which lowers the
    /// sum of the squares of the levels each time, so it can only fire a
    /// bounded number of times between two of those: the flow still stops.
    fn over_the_sill(from: BlockId, here: u8, to: BlockId, there: u8) -> bool {
        there == 0 && held::floor(from) == 0 && held::floor(to) > 0 && held::level(from, here) > held::level(to, 0)
    }


    /// Writes a cell and wakes what that can affect.
    fn set(
        &mut self,
        world: &dyn BlockWorld,
        cell: Cell,
        depth: u8,
        changes: &mut Vec<BlockChange>,
    ) {
        let before = world.block(cell.0, cell.1, cell.2);
        // **A holder keeps its block and changes its level** (`held`): the
        // log is not rewritten as water, and the level goes to the clients by
        // the world's own journal, since no block changed. Woken as any cell
        // is; not a sheet's or a film's -- those are plain water's, and a
        // level in a log neither soaks away nor is levelled through.
        if let Some(holder) = before.filter(|&b| held::holds(b)) {
            world.set_held(cell.0, cell.1, cell.2, depth);
            // **A lip under water is a drowned meadow too** (`garden::drowned`):
            // its blades stand in the water over its top, in its own cell, so
            // it is the holder that loses them and not the block under it --
            // which is under a closed floor and never sees the water.
            if depth > 0 && held::floor(holder) > 0 {
                if let Some(bare) = primitive_shared::garden::drowned(holder) {
                    world.set(cell.0, cell.1, cell.2, bare);
                    changes.push(BlockChange { global_x: cell.0, global_y: cell.1, global_z: cell.2, block_id: bare });
                }
            }
            self.wake(cell);
            // ...and a floor's water is part of the sheet beside it
            // (`sheet_depth`), so it goes on the same list plain water does.
            if depth > 0 && held::floor(holder) > 0 && self.unlevelled.len() < MAX_QUEUE && self.unlevelled_set.insert(cell) {
                self.unlevelled.push_back(cell);
            }
            return;
        }
        let block = fluid::with_depth(depth);
        world.set(cell.0, cell.1, cell.2, block);
        // **Every change of depth is told, because every depth is drawn.**
        //
        // This used to filter: `fluid::surface_height` returned one
        // height for every depth, so a cell going from three eighths to
        // five drew *identically*, and sending it cost a packet, a chunk
        // remesh on every client that could see it (~0.8 ms of their
        // frame budget) and a row in the world's edit overlay, to change
        // nothing. Now each eighth is its own height and the mesher
        // slopes between them, so that same change is a surface visibly
        // settling -- exactly what the player asked to see -- and it has
        // to go out. The remesh cost is real and is paid at
        // `FLOW_INTERVAL`, not at the tick; `visibly_different` is where
        // the filter would go back if a depth ever stopped being drawn.
        if visibly_different(before, block) {
            changes.push(BlockChange {
                global_x: cell.0,
                global_y: cell.1,
                global_z: cell.2,
                block_id: block,
            });
        }
        // **The meadow under the water drowns** (`garden::drowned`). The
        // blades are drawn on any turf with air over it, so a flood that
        // only hid them gave the whole meadow back the moment it soaked
        // away -- "после затопления трава снова появляется". Here, where
        // water is written, rather than in the growth sample: the sample
        // would find the turf under a flood minutes later or never, and
        // the water that drained off before it looked would have changed
        // nothing. One read of the cell below a write; still water is
        // never written, so a sea or a lake the generator laid costs
        // nothing and is never asked.
        if depth > 0 {
            let below = (cell.0, cell.1 - 1, cell.2);
            if let Some(bare) = world.block(below.0, below.1, below.2).and_then(primitive_shared::garden::drowned) {
                world.set(below.0, below.1, below.2, bare);
                changes.push(BlockChange { global_x: below.0, global_y: below.1, global_z: below.2, block_id: bare });
            }
        }
        // Not `cell` itself, and it does not need to be: whatever
        // brought water here took its own turn to do it, and a cell that
        // has just *given* water away has already spent this turn. What
        // did change is what this cell is to its neighbours -- a floor
        // to the one above, a lower side to the four around it -- and
        // those are exactly what `wake` offers.
        self.wake(cell);
        // ...and the sheet it is part of is no longer known to be level,
        // and a film is no longer known not to be one. Only cells the flow
        // has written: water nobody has disturbed -- every sea, every lake
        // the generator laid -- is never looked at by either.
        if depth > 0 && self.unlevelled.len() < MAX_QUEUE && self.unlevelled_set.insert(cell) {
            self.unlevelled.push_back(cell);
        }
        if self.soaks && depth > 0 && depth <= SOAKS_AT_OR_BELOW && self.thin.len() < MAX_QUEUE && self.thin_set.insert(cell) {
            self.thin.push_back((cell, self.clock + SOAK_SECONDS));
        }
        self.douse_round(world, cell, before.map_or(0, fluid::depth), depth, changes);
    }

    /// **Water that has just risen to a torch's wad puts it out**
    /// (`wildfire::doused`): the cell under this one has water over it, and
    /// the four beside it have it standing at `depth` -- which reaches a wad
    /// at `wildfire::FLAME_EIGHTHS`. A standing torch goes out on its pole; a
    /// torch on a wall floats off it, and the stick goes with the water as a
    /// heap's handfuls do (`carried`).
    ///
    /// **Here, where water is written**, for the reason the drowned meadow is
    /// asked here: still water is never written, so the sea and every lake
    /// the generator laid cost nothing, and the water that rose to a torch is
    /// exactly the water that was written. A torch set up beside water that
    /// already reaches it is refused at the hand (`wildfire::
    /// drowns_where_placed`), so nothing is missed by not asking the still.
    ///
    /// **And only when the water crosses the line** -- `was` is the cell's
    /// depth before this write: the cell under, when this one first holds
    /// any; the four beside, when it first stands at the wad. Asked at every
    /// write, it was five reads on every eighth the flow moved, and the
    /// breached pond went over its ceiling in
    /// `what_water_costs_in_the_four_places_a_player_meets_it` (472 thousand
    /// reads against 450). Water already over a line has already put out
    /// whatever was at it, and nothing can be set up at it since.
    fn douse_round(&mut self, world: &dyn BlockWorld, (x, y, z): Cell, was: u8, depth: u8, changes: &mut Vec<BlockChange>) {
        let mut round = [None; 5];
        if was == 0 && depth > 0 {
            round[0] = Some((x, y - 1, z));
        }
        let reaches = |level| primitive_shared::wildfire::wad_under_water(level, false);
        if reaches(depth) && !reaches(was) {
            for (i, (dx, dz)) in SIDES.into_iter().enumerate() {
                round[i + 1] = Some((x + dx, y, z + dz));
            }
        }
        for at in round.into_iter().flatten() {
            let Some(torch) = world.block(at.0, at.1, at.2) else {
                continue;
            };
            match primitive_shared::wildfire::doused(torch) {
                Some(primitive_shared::wildfire::Doused::OutInPlace(out)) => {
                    world.set(at.0, at.1, at.2, out);
                    changes.push(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: out });
                }
                Some(primitive_shared::wildfire::Doused::FloatsOff) => {
                    let velocity = fluid::running_velocity(Self::running_at(world, (x, y, z)));
                    self.carried.push(Carried { at, block: primitive_shared::types::BLOCK_TORCH_SPENT, velocity });
                    world.set(at.0, at.1, at.2, BLOCK_AIR);
                    changes.push(BlockChange { global_x: at.0, global_y: at.1, global_z: at.2, block_id: BLOCK_AIR });
                    // Somewhere water can be now, and nothing else will
                    // notice: `wash_out`'s two lines.
                    self.push(at);
                    self.wake(at);
                }
                None => {}
            }
        }
    }

    /// Is this a cell whose water is the top of a sheet: water, with a
    /// floor under it that will not take any more, and no water over it?
    /// Returns how deep it is.
    ///
    /// The floor is ground, or a full cell of water: anything else under it
    /// is somewhere it can still fall, which is the flow's business and not
    /// a sheet's. Nothing over it, because a cell with water over it is not
    /// the surface -- its surface is further up. Unloaded counts as neither,
    /// so a sheet stops at the edge of what is loaded rather than guessing.
    ///
    /// **Plain water only.** A drowned snag is liquid and has a depth, and
    /// writing a depth back into its cell is writing water over the wood --
    /// the flow never does that, because a full snag beside full water has
    /// nothing to hand on, but a sheet levelled through it would.
    fn sheet_depth(world: &dyn BlockWorld, (x, y, z): Cell) -> Option<u8> {
        let block = world.block(x, y, z)?;
        // **A floor holding water over its top is part of the sheet**, by its
        // level (`held::level`): a trench floored with heaps, or a lip at the
        // brim of a pond, levels with the water beside it to within an eighth
        // rather than resting a wedge of eighths below it, which is what the
        // neighbour rules leave. Its floor is closed, so nothing under it is
        // asked; and with water over it, it is not a surface.
        if held::floor(block) > 0 {
            let here = Self::water_of(world, (x, y, z), block);
            if here == 0 || is_liquid(world.block(x, y + 1, z)?) {
                return None;
            }
            return Some(held::level(block, here));
        }
        let here = fluid::depth(block);
        if here == 0 || fluid::with_depth(here) != block {
            return None;
        }
        let below = world.block(x, y - 1, z)?;
        if Self::holds_water(below) && fluid::depth(below) < fluid::SOURCE_DEPTH {
            return None;
        }
        // ...and over a floor with room in it, this water is still falling.
        if held::floor(below) > 0
            && Self::takes_water(world, below)
            && Self::room_in(below, Self::water_of(world, (x, y - 1, z), below)) > 0
        {
            return None;
        }
        if is_liquid(world.block(x, y + 1, z)?) {
            return None;
        }
        Some(here)
    }

    /// Levels the sheet of water `start` is part of by one pass of
    /// `fluid::level_sheet`: each of its deepest cells hands an eighth to
    /// one of its shallowest.
    ///
    /// **Why the neighbour rules are not enough, and what this is.** They
    /// cannot split a difference of one, so a surface sloping an eighth a
    /// block is at rest under them -- and that wedge was the last thing
    /// the water did that water does not: a channel poured full at one end
    /// stopped five blocks short of its end, and two ponds joined by a
    /// trench stood three quarters of a block apart for ever. Measured on
    /// `a_channel_poured_at_one_end_levels_along_its_whole_length` before
    /// this existed: `[7, 6, 5, 4, 4, 3, 2, 1, 0, 0, 0, 0, 0]`.
    ///
    /// A sheet is found breadth-first through water at one height, every
    /// cell of it the top of its column (`sheet_depth`), up to `SHEET_MAX`
    /// cells -- so, like `draw_on_the_body`, it only ever moves water
    /// between cells joined by water, never over a bank or across a gap.
    ///
    /// **Rejected, and each was tried in this file:**
    ///
    /// * *Levelling at a distance from inside `flow_one`* -- the note in
    ///   `a_pond_drains_down_to_a_wedge_and_no_further`, the test that
    ///   asserted the wedge before this, said why: a wedge is a rest state of the neighbour rules, so a rule
    ///   that can still move water there needs `wake` to reach the whole
    ///   diamond, and that took the reference spill from 17,000 reads to
    ///   101,000. This is the same idea with a trigger of its own -- a
    ///   list of cells the flow has *written*, looked at a few sheets a
    ///   step -- so `wake` stays six cells and a flow step costs what it
    ///   did.
    /// * *Writing the whole sheet to its mean at once.* Levels it, and
    ///   snaps: a wedge eight deep jumped half a block at each end in one
    ///   step. One eighth a pair a pass is a surface that settles while you
    ///   watch it (`fluid::level_sheet`).
    /// * *Finer units*, which would make the wedge shallower rather than
    ///   gone, and are a save format and a vertex byte besides.
    ///
    /// It stops because every pair moves an eighth from one cell to
    /// another at least two shallower, which lowers the same sum of squares
    /// `level_transfer` lowers; a sheet within an eighth of level moves
    /// nothing, is written nowhere, and puts nothing back on the list.
    fn level_one(&mut self, world: &dyn BlockWorld, start: Cell, changes: &mut Vec<BlockChange>) {
        let Some(depth) = Self::sheet_depth(world, start) else {
            return;
        };
        let mut sheet = std::mem::take(&mut self.sheet);
        let mut depths = std::mem::take(&mut self.sheet_depths);
        let mut floors = std::mem::take(&mut self.sheet_floors);
        sheet.clear();
        depths.clear();
        floors.clear();
        self.sheet_seen.clear();
        let floor_at = |(x, y, z): Cell| world.block(x, y, z).map_or(0, held::floor);
        sheet.push(start);
        depths.push(depth);
        floors.push(floor_at(start));
        self.sheet_seen.insert(start);
        let mut head = 0;
        while head < sheet.len() && sheet.len() < SHEET_MAX {
            let (x, y, z) = sheet[head];
            head += 1;
            for (dx, dz) in SIDES {
                let next = (x + dx, y, z + dz);
                if sheet.len() >= SHEET_MAX || !self.sheet_seen.insert(next) {
                    continue;
                }
                if let Some(there) = Self::sheet_depth(world, next) {
                    sheet.push(next);
                    depths.push(there);
                    floors.push(floor_at(next));
                }
            }
        }
        // Every cell of it has been looked at now, whether it moves or not.
        for cell in &sheet {
            self.unlevelled_set.remove(cell);
        }
        let mut before = std::mem::take(&mut self.sheet_before);
        before.clear();
        before.extend_from_slice(&depths);
        // **The sea is held at its level** -- see `is_the_sea`.
        let moved = if self.is_the_sea(start.1, sheet.len()) {
            fluid::water_table(&mut depths)
        } else {
            fluid::level_sheet_over(&mut depths, &floors)
        };
        if moved {
            for (i, &cell) in sheet.iter().enumerate() {
                if depths[i] != before[i] {
                    // `set` puts it back on the list: the next pass looks
                    // again, which is how an eighth a pass becomes level.
                    // A level, written back as the water over the floor.
                    self.set(world, cell, depths[i] - floors[i], changes);
                    // ...and the cell itself goes to the flow, which `set`
                    // leaves out because a cell the flow writes is one it
                    // has just examined. This one has not been: the edge of
                    // a sheet raised from one eighth to three is an edge
                    // that now pours onto the dry floor beside it, and
                    // without this it stood there at three for ever.
                    self.push(cell);
                }
            }
        }
        self.sheet = sheet;
        self.sheet_depths = depths;
        self.sheet_floors = floors;
        self.sheet_before = before;
    }

    /// Is a sheet at height `y`, of `cells` cells as `level_one` found it,
    /// the sea -- open water that is held full rather than levelled?
    ///
    /// **At the sea's own height, and bigger than a sheet walk can finish**
    /// (`SHEET_MAX`). Measured before this existed
    /// (`what_water_costs_in_the_four_places_a_player_meets_it`): a pit
    /// five by five and four deep cut through to the sea left 778 cells of
    /// the sea's surface below full, the shallowest a quarter of a block
    /// down -- a dimple in the sea beside the beach that never filled,
    /// because conservation spread the pit's 896 eighths over the few
    /// hundred cells a sheet walk reaches and nothing past them ever heard
    /// of it. A river cut into a ditch kept 184 cells an eighth low, the
    /// same way. The ocean is not a pond: what a pit takes from it is
    /// nothing, and its level beside the cut should be its level everywhere.
    ///
    /// So the sea is a water table. A sheet at the generator's `SEA_LEVEL`
    /// that reaches `SHEET_MAX` cells is the open sea, or a river joined to
    /// it (the generator cuts every river down to that level), and its
    /// shallow cells are refilled an eighth or two a pass
    /// (`fluid::water_table`) instead of levelled. The flow does the rest:
    /// a pit cut from the sea fills to the sea's level and the sea is the
    /// same afterwards. A lake is above sea level by construction
    /// (`LAKE_MIN_WATER`), so every lake, pond and barrel is as finite and
    /// as drainable as it was.
    ///
    /// What this gives away, said plainly: a player's own reservoir dug
    /// down to exactly the sea's height and two hundred and fifty-six
    /// cells across is a spring. Dug below the water table, it fills from
    /// it, which is what a pit by the sea does.
    ///
    /// Rejected: **asking the generator whether a column is ocean.** True
    /// for the sea and false for the rivers, which are the half of this a
    /// player meets inland; and the flow has no generator, only a
    /// `BlockWorld`. Rejected: **any big sheet at or below sea level.** A
    /// flooded cavern forty blocks down would become a spring the first
    /// time a player drained it. Rejected: **walking further**, so the
    /// whole sea shares the loss. It is the honest model and the one that
    /// cannot be paid for: the sea is every loaded column of it, and the
    /// loss per cell rounds to nothing anyway -- the dimple is the rounding.
    fn is_the_sea(&self, y: i32, cells: usize) -> bool {
        self.sea_level == Some(y) && cells >= SHEET_MAX
    }

    /// Should this film of water soak away now?
    ///
    /// **One eighth, on ground, under nothing wet, beside nothing deeper
    /// than two.** Conservation leaves films: a pond drained through a hole
    /// keeps an eighth in every cell of its bed, and once `level_one`
    /// spreads a spill as far as its water goes, a pond let out over a
    /// field is a film over the field. An eighth of a block across a
    /// meadow is still water to the collider, the fog and the frost, and it
    /// never went anywhere -- the ankle-deep sea over everything a player
    /// has ever drained, which this file has been through once already.
    ///
    /// *Beside nothing deeper than two* rather than nothing deeper than
    /// one, because a sheet levelled to within an eighth is a mix of ones
    /// and twos, and a one that had to wait for every two beside it would
    /// wait for ever. When it goes, the twos level into the hole, and the
    /// ones they leave go in their turn -- so a sheet a quarter of a block
    /// deep or less on open ground soaks away from its edges, and anything
    /// deeper is a pond and stays. Not water over it (the bottom of a
    /// column), and under it ground or a *full* cell of water and nothing
    /// else -- a part-full one is a fall's kept eighth or a column still
    /// filling, which is the flow's business.
    ///
    /// **A film on a full body of water joins the body.** "Вылил болотную
    /// воду в море, а она лежит отдельным слоем поверх": a stream let out
    /// of a marsh into the sea arrives at the sea's surface with nowhere to
    /// fall -- every cell under it is full -- so conservation spread it
    /// across the sea as a sheet an eighth deep, one cell *over* the sea,
    /// and nothing ever took it away, because this rule asked for ground
    /// under a film. That sheet was drawn as a second surface a hand above
    /// the first, with a wall round its edge, and it stood there for ever.
    /// An eighth of a block on a sea or a lake is the body's level risen by
    /// an eighth, which the cells cannot say; so after the same wait as a
    /// film on a meadow it is the body's, and the body is what is drawn.
    /// Anything deeper than a film is a real rise, and stays to level out
    /// over the body as it always did.
    ///
    /// **An eighth at a time, and two deep counts.** Returns what the cell
    /// holds once an eighth has gone. This used to take only a single eighth,
    /// whole: a film of one went, a two waited for a one to open beside it
    /// and level into the hole, and the ones it left waited their own twenty
    /// seconds -- so a sheet dried a ring at a time from its rim inward.
    /// Measured on the breached pond in
    /// `what_water_costs_in_the_four_places_a_player_meets_it`, 1,936 eighths
    /// let out over a field: nine tenths of them still on the field after
    /// nine minutes, and the last gone after fourteen, the middle of the
    /// field a shining sheet of twos the whole time. Soaking a two to a one
    /// lets the middle dry with the rim -- the field is seen to dry rather
    /// than to shrink -- and the one then waits its own time like any other.
    /// A sheet three deep or more is still a pond, and on its own floor
    /// (walls round it) still stands for ever.
    ///
    /// Rejected: **a whole two at once**, which is the same speed with a
    /// step of a quarter block in it; and **a shorter wait**, which dries a
    /// fresh spill before the player has seen where it ran.
    fn soaks_away(world: &dyn BlockWorld, (x, y, z): Cell) -> Option<u8> {
        let block = world.block(x, y, z)?;
        let here = fluid::depth(block);
        if here == 0 || here > SOAKS_AT_OR_BELOW || fluid::with_depth(here) != block {
            return None;
        }
        let under = world.block(x, y - 1, z)?;
        // Plain water only, as a sheet's floor is (`sheet_depth`): a drowned
        // snag is liquid and full, and is not a body to join. And only a
        // single eighth joins it: a quarter of a block over a lake is a rise
        // the lake levels, not a film on it.
        let on_a_body = here == 1
            && fluid::is_source(under)
            && primitive_shared::types::block_kind(under) == primitive_shared::types::BLOCK_WATER;
        if (Self::holds_water(under) && !on_a_body) || world.block(x, y + 1, z).is_none_or(is_liquid) {
            return None;
        }
        SIDES
            .iter()
            .all(|(dx, dz)| {
                world
                    .block(x + dx, y, z + dz)
                    .is_some_and(|beside| fluid::depth(beside) <= SOAKS_AT_OR_BELOW + 1)
            })
            .then_some(here - 1)
    }

    /// Water that has reached a block somebody has been quarrying takes
    /// the rest of that block with it.
    ///
    /// **A bite is a hole in the block, and a hole is all a lake needs.**
    /// The player asked for water to flow into the space a dig opens, and a
    /// cell cannot hold three quarters of a granite block *and* the water
    /// standing in the quarter that is gone: one cell is one id. So the
    /// remainder goes, and the cell is air the flow can fill on the next
    /// pass.
    ///
    /// **And it gives nothing back** -- no drop, no stone in the pack.
    /// That is the decision rather than an omission: cutting into a
    /// cistern from the wet side costs you the block you were half way
    /// through, and walking round to drain it from the dry side first is
    /// the plan the mechanic exists to make you form. It also keeps the
    /// fluid simulation out of the business of spawning items, which is
    /// the one thing in this file that would need a `Context`.
    ///
    /// Only a *bitten* block: a whole one holds a lake back exactly as it
    /// always has, so nothing a player built leaks.
    ///
    /// **A heap is washed only by water that is running** ([`Self::erodes`]),
    /// and what it was made of goes downstream (`carried`). A heap -- a
    /// handful set down, a floor dug down from the top, the same id -- is
    /// what a player fills a trench with, and water standing beside one
    /// took it the moment it was laid: a trench by a pond could not be
    /// filled at all, and the handfuls went nowhere. Still water leaves
    /// it; a stream carries it off and drops it where it slows. A face cut
    /// into from the side is still the cistern above, and still gives
    /// nothing.
    fn wash_out(&mut self, world: &dyn BlockWorld, cell: Cell, water: Cell, changes: &mut Vec<BlockChange>) {
        let washed = world.block(cell.0, cell.1, cell.2);
        if let Some(block) = washed.filter(|&b| Self::is_heap(b)) {
            let velocity = fluid::running_velocity(Self::running_at(world, water));
            self.carried.push(Carried { at: cell, block, velocity });
        }
        // **What the heap held stays where it was**, as plain water
        // (`held::left_behind`): a heap carried off a trench's floor takes its
        // earth and not the trench's water, which would be an eighth or six
        // gone out of the world with it.
        let left = washed.map_or(BLOCK_AIR, |b| held::left_behind(Self::water_of(world, cell, b)));
        world.set(cell.0, cell.1, cell.2, left);
        changes.push(BlockChange {
            global_x: cell.0,
            global_y: cell.1,
            global_z: cell.2,
            block_id: left,
        });
        // The cell itself as well as its neighbours: it has just become
        // somewhere water can be, and nothing else is going to notice.
        self.push(cell);
        self.wake(cell);
    }

    /// A bite out of the top: a heap of handfuls, or a floor dug down, which
    /// are one id (`dig::heaped`). Not a turf lip, which the roots hold.
    fn is_heap(block: BlockId) -> bool {
        matches!(primitive_shared::dig::bite(block), Some((primitive_shared::dig::Side::PosY, _)))
            && !primitive_shared::dig::is_turf_lip(block)
    }

    /// Which way, and how hard, the water in `cell` is running
    /// (`fluid::running`).
    fn running_at(world: &dyn BlockWorld, (x, y, z): Cell) -> (f32, f32) {
        fluid::running(x, y, z, &|x, y, z| world.block(x, y, z))
    }

    /// Does the water in `water` take the bitten block in `bitten`? A face
    /// cut from the side or below, always (the cistern, `wash_out`); a heap,
    /// only while the water is running.
    fn erodes(world: &dyn BlockWorld, water: Cell, bitten: BlockId) -> bool {
        if !primitive_shared::dig::is_dug(bitten) || primitive_shared::dig::is_turf_lip(bitten) {
            return false;
        }
        if !Self::is_heap(bitten) {
            return true;
        }
        let (px, pz) = Self::running_at(world, water);
        px != 0.0 || pz != 0.0
    }

    /// One cell's worth of work: where does this cell's water go?
    ///
    /// **Water is moved, not recomputed.** The old rule asked what a
    /// cell's depth *should* be given its neighbours, and answered with
    /// a number -- which meant a source was full by definition and no
    /// pond could ever be emptied. Every change here is a transfer:
    /// what this cell loses, another gains, to the unit. See the note
    /// on `fluid::level_transfer`.
    ///
    /// `budget` counts these, not the lookups inside them, and that
    /// mattered less when the most an update could do was six reads --
    /// this cell, the one below it, the four beside it. A cell that has
    /// given water away now also searches (`draw_on_the_body`), and a
    /// search walks up to eighty-five. **A cell is still the unit of
    /// budget anyway**, because the alternative is stopping half way
    /// through one and remembering where, and a mechanic that can leave
    /// a cell half-updated is a mechanic that can lose an eighth. What
    /// the budget therefore has to be read as is "cells, and the reads
    /// they may cost"; the worst tick is measured in
    /// `the_reference_spill_costs_no_more_than_it_was_measured_to_cost`
    /// and the reasoning about the ceiling is on `SEARCH_RANGE`.
    fn flow_one(&mut self, world: &dyn BlockWorld, cell: Cell, changes: &mut Vec<BlockChange>) {
        let (x, y, z) = cell;
        let Some(block) = world.block(x, y, z) else {
            // **Not loaded: leave it alone rather than guess -- but do
            // not forget it.** This is the cell a flood was about to
            // reach when the chunk it lives in went away, and dropping
            // it is how a flood used to stop dead on a straight line for
            // ever. Nothing else is holding the front: the last *loaded*
            // cell was examined before the eviction, saw four loaded
            // neighbours, and left the queue with a clean conscience, so
            // it will never put itself on the slow list either.
            self.mark_stalled(cell);
            return;
        };
        if !Self::takes_water(world, block) {
            return; // solid ground
        }
        let was = Self::water_of(world, cell, block);
        if was == 0 {
            // Air with nothing in it. Something else will fall or flow
            // into it and wake it again; there is nothing here to move.
            return;
        }
        let mut here = was;

        // ---- down first, and all of it ----
        //
        // Water does not half-fall. Given somewhere to go down it goes,
        // and only what is left over spreads -- doing it the other way
        // round makes a waterfall that puddles at its own lip.
        let below = (x, y - 1, z);
        match world.block(below.0, below.1, below.2) {
            None => {
                // The floor is not loaded. Guessing here is how water
                // pours into a chunk that turns out to be stone.
                self.mark_stalled(cell);
                return;
            }
            // **A bite in the floor is washed through**, and this tick does
            // nothing else: the cell below becomes air here and the water
            // falls into it on the next pass, which is one flow interval
            // away. Free to ask -- the block is already read.
            // ...but not a turf lip (`dig::is_turf_lip`): the roots hold
            // it, and a stream let down a meadow runs over the slope rather
            // than cutting a gully through the lip of every rise.
            // ...and a heap only under water that is running (`erodes`).
            // **Only through faces that are open** (`held::passes`): a hollow
            // log's floor holds its water up and its roof keeps the rain's
            // out, so between it and the cell under or over it is a wall.
            Some(under) if !held::passes(block, under, (0, -1, 0)) => {}
            Some(under) if Self::erodes(world, cell, under) => {
                self.wash_out(world, below, cell, changes);
                return;
            }
            Some(under) if Self::takes_water(world, under) => {
                // **Room is what is left over the floor** (`held::capacity`): a
                // lip under a stream fills to its cell's top and no further, and
                // the rest stands in the cell over it. Counted as the floor's
                // *level* so `fall_transfer`'s room is the same arithmetic.
                let there = Self::water_of(world, below, under);
                let there_level = held::level(under, there);
                // **A fed cell keeps its last eighth** -- which is what
                // makes a waterfall a column rather than drops in every
                // other cell. The whole argument, and what was weighed
                // against it, is on `fluid::fall_keeping`. The reads that
                // answer "fed" are paid only when the fall would empty
                // the cell, which is the only case the answer changes.
                let fed = fluid::fall_transfer(here, there_level) == here && self.is_fed(world, cell);
                let moved = fluid::fall_keeping(here, there_level, fed);
                if moved > 0 {
                    self.set(world, below, there + moved, changes);
                    here -= moved;
                    self.set(world, cell, here, changes);
                    // ...and then draw on the body behind it. **This is
                    // the cell the whole search exists for**: the one
                    // over the hole, which empties itself downward every
                    // step and is refilled a neighbour at a time. Left
                    // out of this branch -- which is how it was written
                    // first -- the drain is fed by diffusion and the
                    // lake behind it settles into a wedge with nearly
                    // half of itself still standing in it.
                    self.draw_on_the_body(world, cell, here, &[None; 4], changes);
                    // Falling is the whole of this cell's turn
                    // otherwise. What is left spreads on the next one,
                    // by which time the cell below has had its own turn
                    // and may have taken more.
                    return;
                }
            }
            Some(_) => {}
        }

        // ---- then level, with each side in turn ----
        //
        // `here` is spent as it goes, so the second side is offered what
        // is actually left rather than what there was to begin with.
        // Without that a cell with four empty neighbours would promise
        // each of them half of the same water.
        let mut waiting_on_a_chunk = false;
        // What each side holds *now*. The search below is seeded from
        // it, so a cell that ends up looking further afield does not pay
        // to read its own four neighbours a second time -- and it has to
        // be what they hold after this pass rather than before it, or a
        // side this cell has just poured into reads as a place to pour
        // into again.
        let mut sides = [None; 4];
        for (i, (dx, dz)) in SIDES.into_iter().enumerate() {
            let side = (x + dx, y, z + dz);
            match world.block(side.0, side.1, side.2) {
                None => waiting_on_a_chunk = true,
                // ...and a bite in the wall beside it, on the same terms.
                // The side is left out of this pass's arithmetic -- it is
                // rock until the wash lands -- so nothing is promised to a
                // cell that is not yet somewhere water can be.
                // A hollow log's flank is a wall, its ends are water's way
                // through (`held::passes`).
                Some(there_block) if !held::passes(block, there_block, (dx, 0, dz)) => {}
                Some(there_block) if Self::erodes(world, cell, there_block) => {
                    self.wash_out(world, side, cell, changes);
                }
                Some(there_block) if Self::takes_water(world, there_block) => {
                    let there = Self::water_of(world, side, there_block);
                    // By level, not by amount (`sideways`): the floor of a
                    // half-dug cell beside this one is water's floor there.
                    let moved = Self::sideways(block, here, there_block, there);
                    if moved > 0 {
                        self.set(world, side, there + moved, changes);
                        here -= moved;
                    }
                    sides[i] = Some((there + moved, there_block));
                }
                Some(_) => {}
            }
        }
        if here != was {
            self.set(world, cell, here, changes);
        }

        // ---- and what has just emptied draws on what is behind it ----
        //
        // **This is the difference between water that spreads and water
        // that flows.** Falling and levelling only ever look at a
        // neighbour, so news of a hole travels one cell a step and half
        // of it is lost at each one: a lake whose bed is cut through at
        // a corner empties at a rate that has nothing to do with how
        // much water is standing behind the cut, and a channel dug out
        // of a pond runs for four blocks and stops. What the model was
        // missing is not a rule about holes -- it is that a body of
        // water is *one thing*, and taking water out of one part of it
        // draws on the rest.
        //
        // So a cell that has just given water away -- fallen down a
        // hole, or levelled into a gap -- looks along the water it is
        // part of for somewhere deeper within `SEARCH_RANGE`, and takes
        // the same half-difference a neighbour would have given it. The
        // draw then spreads outward at `SEARCH_RANGE` cells a step
        // rather than one, because every cell it takes from has itself
        // given water away and draws in its turn.
        //
        // **"Has just given water away" is what makes this provable, and
        // it is not a cheap trick.** Levelling at a distance sounds
        // like the same rule and is not: a wedge -- a surface sloping
        // one eighth per block -- is a *rest state* under the neighbour
        // rules, and a rule that could still move water there would need
        // `wake` to reach `SEARCH_RANGE` in every direction rather than
        // one. Written that way, the sweep in
        // `random_ground_comes_to_rest_where_the_rules_call_it_rest`
        // found the queue draining with work left to do on the second
        // seed it tried. Water having moved *here* is local knowledge,
        // the six-cell `wake` already delivers it exactly, and at rest
        // no cell has moved, so this cannot fire -- the fixed point is
        // the one the neighbour rules had, unchanged.
        //
        // The two guards in front of it are the cost control, and they
        // are answered out of numbers this pass already had: still water
        // moves nothing and so never looks, which is every cell of every
        // ocean; and a cell within one eighth of full has no room for
        // half of any difference.
        if here < was {
            self.draw_on_the_body(world, cell, here, &sides, changes);
        }
        // Only water waits on a chunk. An empty cell beside an unloaded
        // one has nothing to resume doing, and putting those on the list
        // would multiply it by the volume of air along the border.
        if here > 0 && waiting_on_a_chunk {
            self.mark_stalled(cell);
        }
    }

    /// Will something hand this cell more water: the cell above holding
    /// any, or a side that would level into it once it is down to one
    /// eighth?
    ///
    /// **Strict on purpose**, and `fluid::fall_keeping` says why: a side
    /// that merely *has* water is how a drained lake's last eighth at the
    /// lip would hold a whole fall up in the air for ever. A side that
    /// would pour is a side that is not at rest, so a kept eighth always
    /// has a neighbour about to move. An unloaded neighbour feeds nothing:
    /// the cell that could not see past it is on the slow list already.
    fn is_fed(&self, world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
        // Fed only through an open face (`held::passes`), so a log's last
        // eighth is not kept for water standing along its flank.
        let Some(here) = world.block(x, y, z) else {
            return false;
        };
        if world
            .block(x, y + 1, z)
            .is_some_and(|above| held::passes(above, here, (0, -1, 0)) && Self::water_of(world, (x, y + 1, z), above) > 0)
        {
            return true;
        }
        SIDES.into_iter().any(|(dx, dz)| {
            world.block(x + dx, y, z + dz).is_some_and(|side| {
                held::passes(side, here, (-dx, 0, -dz))
                    && fluid::level_transfer(
                        held::level(side, Self::water_of(world, (x + dx, y, z + dz), side)),
                        held::level(here, 1),
                    ) > 0
            })
        })
    }

    /// Takes a share of whatever is standing within reach, into a cell
    /// that has just given water away.
    ///
    /// `sides`, where the caller has them, is what the four neighbours
    /// hold *now*; `[None; 4]` means "read them yourself", which is what
    /// the falling branch passes because it never looked sideways.
    fn draw_on_the_body(
        &mut self,
        world: &dyn BlockWorld,
        cell: Cell,
        here: u8,
        sides: &[Option<(u8, BlockId)>; 4],
        changes: &mut Vec<BlockChange>,
    ) {
        // A cell within one eighth of full has no room for half of any
        // difference, so there is nothing to look for. By level: a floor
        // half way up with three eighths over it is a cell at seven.
        let own = world.block(cell.0, cell.1, cell.2).unwrap_or(BLOCK_AIR);
        let here_level = held::level(own, here);
        if here_level + 2 > fluid::SOURCE_DEPTH {
            return;
        }
        let Some((from, deeper, deeper_block)) = self.deeper_within_reach(world, cell, here_level, sides) else {
            return;
        };
        // Half the levels' difference, and never more than the far cell holds
        // over its own floor or this one has room for (`sideways`).
        let moved = fluid::level_transfer(held::level(deeper_block, deeper), here_level)
            .min(deeper)
            .min(Self::room_in(own, here));
        if moved > 0 {
            self.set(world, from, deeper - moved, changes);
            self.set(world, cell, here + moved, changes);
        }
    }

    /// The nearest cell this one could draw on: somewhere at the same
    /// height, reachable through water, holding at least two eighths
    /// more than `here`. Returns it and how deep it is.
    ///
    /// **Breadth-first through water, and only through water.** The path
    /// matters as much as the far end: a search that walked through air
    /// would find a puddle on the other side of a bank and drag it over
    /// the bank, which is water going through a wall. Every cell on the
    /// path holds water, so what comes back is part of the same body --
    /// and moving an eighth from one part of a connected body of water
    /// to another is what a body of water *is*.
    ///
    /// Nearest rather than deepest, which is a deliberate difference
    /// from the mod this behaviour is named after. Deepest needs the
    /// whole diamond walked every time; nearest stops at the first ring
    /// with an answer, and the two agree in the end anyway, because the
    /// cell this one draws from has itself given water away and draws in
    /// its turn on the step after.
    ///
    /// The four sides are seeded from what the levelling pass has
    /// already read and are tested as sources without a read of their
    /// own, so this costs nothing at all for the ring it starts from --
    /// which is where the answer is most of the time.
    fn deeper_within_reach(
        &mut self,
        world: &dyn BlockWorld,
        (x, y, z): Cell,
        here: u8,
        sides: &[Option<(u8, BlockId)>; 4],
    ) -> Option<(Cell, u8, BlockId)> {
        // Taken out of `self` and put back at the end, because `set`
        // wants `&mut self` and a scratch buffer borrowed across it
        // would not compile. Nothing reads it between calls.
        let mut seen = std::mem::take(&mut self.search);
        seen.clear();
        // **The cell's own block, read, and not air.** The walk starts from
        // this cell as much as from the sides seeded below, and every step it
        // takes asks `held::passes` of the block it steps *from*. This said
        // the cell's block was never asked of and stood in `BLOCK_AIR` for it
        // -- and air is open on every face, so a hollow log emptying down its
        // channel walked straight out through its own bark and drew the pool
        // lying along its flank into its core: water through a wall, the one
        // thing the log's closed sides exist to stop
        // (`a_hollow_log_emptying_through_its_end_draws_nothing_through_its_flank`).
        // One read, paid only by a cell that has just given water away.
        let own = world.block(x, y, z).unwrap_or(BLOCK_AIR);
        seen.push(((x, y, z), 0, own));
        // Marked as soon as a cell is *looked at*, whatever it turned out
        // to be: a dry or solid cell answers the same way the second time
        // within one search, so a second read of it is a read for nothing.
        // ...except a holder looked at across a face that is shut
        // (`held::passes`), which is not marked: its open end may be met
        // from another side.
        let mut marks = [0u64; SEARCH_WORDS];
        let bit_of = |(cx, _, cz): Cell| -> (usize, u64) {
            let bit = ((cx - x + SEARCH_RANGE) * SEARCH_SIDE + (cz - z + SEARCH_RANGE)) as usize;
            (bit / 64, 1u64 << (bit % 64))
        };
        let (word, bit) = bit_of((x, y, z));
        marks[word] |= bit;
        let mut found = None;
        for (i, (dx, dz)) in SIDES.into_iter().enumerate() {
            let Some((there, there_block)) = sides[i] else { continue };
            let (word, bit) = bit_of((x + dx, y, z + dz));
            marks[word] |= bit;
            if there == 0 {
                // A dry side is not on the path and cannot be drawn on.
                continue;
            }
            // `here` is a level (`held::level`), and so is what it is
            // measured against: a floor's water stands on its floor.
            if found.is_none() && held::level(there_block, there) >= here + 2 {
                found = Some(((x + dx, y, z + dz), there, there_block));
            }
            seen.push(((x + dx, y, z + dz), 1, there_block));
        }

        let mut head = 0;
        while head < seen.len() && found.is_none() {
            let (at, distance, from) = seen[head];
            head += 1;
            if distance >= SEARCH_RANGE {
                continue;
            }
            for (dx, dz) in SIDES {
                let next = (at.0 + dx, y, at.2 + dz);
                let (word, bit) = bit_of(next);
                if marks[word] & bit != 0 {
                    continue;
                }
                let Some(block) = world.block(next.0, next.1, next.2) else {
                    marks[word] |= bit;
                    // Not loaded: impassable, and nothing more. It is
                    // deliberately *not* put on the slow list --
                    // `flow_one` lists a cell whose own neighbour it
                    // could not read, and listing every cell whose
                    // search merely brushed a border would multiply that
                    // list by the area of the search instead of by the
                    // length of the shore.
                    continue;
                };
                if !held::passes(from, block, (dx, 0, dz)) {
                    continue;
                }
                marks[word] |= bit;
                if !Self::takes_water(world, block) {
                    continue;
                }
                let there = Self::water_of(world, next, block);
                if there == 0 {
                    continue;
                }
                if held::level(block, there) >= here + 2 {
                    found = Some((next, there, block));
                    break;
                }
                seen.push((next, distance + 1, block));
            }
        }
        self.search = seen;
        found
    }

    /// Reorders the queue so that the `take` cells this step examines are
    /// the ones nearest a player -- with an eighth of them kept for the
    /// oldest waiting, wherever they are. Only called when the queue is
    /// longer than the budget; under it, every cell is examined anyway and
    /// the order is the one it always was.
    ///
    /// **Why the budget needs an order at all.** A step examines at most
    /// `budget` cells, and past that the queue used to be first come first
    /// served: a flood a player started on the far side of the loaded world
    /// and walked away from took the same share of every step as the water
    /// running round the feet of the player standing in it, so the water
    /// somebody was *watching* slowed down for water nobody was. Nearest
    /// first spends the budget where it is seen.
    ///
    /// **Why an eighth is kept for the oldest.** Nearest first alone
    /// starves: a player standing beside a cut that runs for minutes keeps
    /// the near cells busy every step, and a far flood would not move one
    /// cell until they stopped. With a share kept for the front of the
    /// queue the far water goes on at an eighth of the pace rather than
    /// stopping, and is finished when the near water is
    /// (`a_flood_by_a_player_is_not_kept_waiting_by_one_across_the_map`).
    ///
    /// Distance is horizontal, the larger of the two axes, plus the height
    /// apart: cheap, and the shape the loaded world is. Linear in the
    /// queue (`select_nth_unstable`), with every cell's distance worked out
    /// once; nothing is sorted. Rejected: **a heap keyed by distance**,
    /// kept as cells are pushed. The players move, so every key goes stale
    /// a second after it was taken, and re-keying a heap is the same pass
    /// as this with a heap's upkeep on top. Rejected: **two queues, near
    /// and far**, split at a fixed radius -- cheaper, and wrong at the one
    /// time it matters: two players and a flood between them.
    fn nearest_first(&mut self, take: usize) {
        if self.near.is_empty() || take == 0 {
            return;
        }
        let near = &self.near;
        let distance = |(x, y, z): Cell| -> u32 {
            near.iter()
                .map(|&(px, py, pz)| {
                    (x - px).unsigned_abs().max((z - pz).unsigned_abs()) + (y - py).unsigned_abs()
                })
                .min()
                .unwrap_or(0)
        };
        let oldest = take / OLDEST_SHARE;
        let mut order = std::mem::take(&mut self.order);
        let mut cells = std::mem::take(&mut self.order_cells);
        order.clear();
        cells.clear();
        cells.extend(self.queue.drain(..));
        // The oldest share first, as they were; then the rest by distance.
        order.extend(cells.iter().enumerate().skip(oldest).map(|(i, &c)| (distance(c), i as u32)));
        let nearest = take - oldest;
        if nearest > 0 && nearest < order.len() {
            order.select_nth_unstable(nearest - 1);
        }
        // Chosen cells in queue order, then everything else in queue order:
        // within either, first come is still first served.
        let mut chosen = vec![false; cells.len()];
        for flag in chosen.iter_mut().take(oldest) {
            *flag = true;
        }
        for &(_, i) in &order[..nearest.min(order.len())] {
            chosen[i as usize] = true;
        }
        self.queue.extend(cells.iter().zip(&chosen).filter(|(_, &c)| c).map(|(&cell, _)| cell));
        self.queue.extend(cells.iter().zip(&chosen).filter(|(_, &c)| !c).map(|(&cell, _)| cell));
        self.order = order;
        self.order_cells = cells;
    }

    /// Puts a cell on the slow queue, if it is not already on it.
    fn mark_stalled(&mut self, cell: Cell) {
        if self.stalled.len() >= MAX_QUEUE {
            return;
        }
        if self.stalled_set.insert(cell) {
            self.stalled.push_back(cell);
        }
    }

    /// One waiting cell: has the chunk it was stopped by arrived?
    ///
    /// Nothing is computed here -- the cell is simply re-offered to the
    /// ordinary machinery, along with whichever of its neighbours can be
    /// seen now. A cell that was already right computes to itself and
    /// drops straight out of the queue, so the steady cost of a border
    /// that never loads is six reads per waiting cell per retry.
    ///
    /// **The cell itself is offered as well as its sides**, and the
    /// difference matters for the two ways a cell gets on this list.
    /// One is a cell of water that could not see past its own border:
    /// what has to be re-examined is what is *beyond* it, so the sides
    /// are the point. The other is a cell that was not loaded at all
    /// when the front reached it -- there the cell itself is the thing
    /// that has never been worked out, and offering only its sides
    /// would look at four cells that are all already right and leave
    /// the hole in the middle.
    fn retry_one(&mut self, world: &dyn BlockWorld, cell: Cell) {
        let (x, y, z) = cell;
        let Some(block) = world.block(x, y, z) else {
            // Still nothing there. **Keep it.** Forgetting a cell whose
            // chunk has not come back yet is the same bug as never
            // listing it: a player who walks away from a flood and
            // returns a minute later is the ordinary case, not the
            // exotic one, and five seconds of patience is not enough
            // patience.
            self.mark_stalled(cell);
            return;
        };
        self.push(cell);
        if !is_liquid(block) && !Self::takes_water(world, block) {
            return; // solid ground now: nothing here can ever flow
        }
        let mut still_waiting = false;
        for (dx, dz) in SIDES {
            let side = (x + dx, y, z + dz);
            match world.block(side.0, side.1, side.2) {
                None => still_waiting = true,
                Some(_) => self.push(side),
            }
        }
        // Only water goes back on the list. An empty cell beside an
        // unloaded one has nothing to resume doing, and keeping those
        // would multiply the list by the volume of air along the
        // border -- the same rule `flow_one` applies at the end of an
        // ordinary update.
        if still_waiting && is_liquid(block) {
            self.mark_stalled(cell);
        }
    }
}

/// Rain, as far as standing water is concerned.
///
/// ## Why there is a spring in a game that took the springs out
///
/// The endless source went for a good reason and is not coming back:
/// a pond that refills itself is a pond that cannot be drained, and
/// draining one is most of what a player wants to do with water. But a
/// world where every eighth is accounted for and none is ever added is
/// a world that only ever gets drier -- every channel dug, every bucket
/// carried and every hole in a lake bed is one-way, and after a long
/// enough game the map is a record of everywhere somebody has been.
///
/// So the sky puts water back, and everything about how it does it is
/// chosen to keep the pond drainable:
///
/// * **It only deepens water that is already there.** See
///   `fluid::rain_transfer` for why -- briefly, the sky reaches every
///   open cell in the world, and one eighth is drawn exactly like
///   eight, so a rule that wet dry ground would flood the landscape on
///   screen the moment it started raining.
/// * **It refuses any cell that has somewhere to send its water** --
///   anything that can fall, anything that can level into a neighbour.
///   That is what makes a drain win: while a pond is running out
///   through a cut, every cell of it is a cell water is leaving, and
///   the sky cannot touch one. Rain fills a pond that is *standing*,
///   which is the only kind of pond there is anything to fill.
/// * **It is slow, and it is local.** Four drops every two seconds
///   around each player, so the sky adds two eighths a second to a
///   world in which one cut passes eight. A player who wants a pond
///   emptied in the rain digs a second channel; a player who wants one
///   kept digs a roof.
///
/// ## Why it is driven from outside
///
/// It needs to know where the players are, and this file knows nothing
/// about players. The tick loop hands in their positions and whether it
/// is raining, and gets back the cells it changed so it can tell the
/// flow simulation about them -- which it must, because water that
/// arrives and is never examined sits there until something else nearby
/// is disturbed.
///
/// **Every drop is broadcast.** This said the opposite while every depth
/// was drawn alike; each eighth is drawn at its own height now, and a drop
/// the clients were not told about was a pond drawn an eighth lower than
/// the server held it, for as long as nothing else moved it -- which, for
/// water the sky only touches when it is standing, is for ever. `fall`
/// hands back the new block with each cell so the caller cannot forget.
pub struct Rainfall {
    since: f32,
    rng: Rng,
}

/// How long between showers, in seconds.
///
/// Not the tick, and not `FLOW_INTERVAL` either. What this decides is
/// how fast the sky can fill a pond, and the number that matters is how
/// it compares with what a drain passes: a one-block cut moves up to
/// eight eighths a flow step, which is thirty-two a second, and this is
/// two. The sky is sixteen times slower than a hole, and that ratio is
/// the whole of why `a_pond_in_the_rain_still_empties_through_a_cut`
/// holds.
const RAIN_INTERVAL: f32 = 2.0;

/// How many columns each player's neighbourhood gets per shower.
const DROPS_PER_PLAYER: usize = 4;

/// How far from a player rain is simulated, in blocks.
///
/// Rain is only ever simulated where somebody can see it, for the same
/// reason chunks are only loaded there. Weather over an empty continent
/// changing the world is a cost with nobody to notice it -- and, worse,
/// a cost that grows with the size of the map rather than with the
/// number of people playing.
const RAIN_RADIUS: i32 = 48;

/// How far above and below a player a drop is looked for.
///
/// **A drop falls from the sky, so the honest search is the whole
/// column** -- and a whole column is two hundred and fifty-six reads,
/// four times a shower, per player. Bounding it to the storeys around
/// the player costs the case of rain filling a pond on a mountain top
/// while the player stands in the valley, which is rain nobody is
/// looking at, and buys back three quarters of the reads.
const RAIN_ABOVE: i32 = 32;
const RAIN_BELOW: i32 = 32;

impl Default for Rainfall {
    fn default() -> Self {
        Self::new()
    }
}

impl Rainfall {
    pub fn new() -> Self {
        Self {
            since: 0.0,
            rng: Rng::from_clock(),
        }
    }

    /// The same, repeatable, for tests.
    pub fn seeded(seed: u64) -> Self {
        Self {
            since: 0.0,
            rng: Rng::seeded(seed),
        }
    }

    /// Has enough time passed for another shower?
    ///
    /// Separate from `fall` so that the tick loop only pays for
    /// collecting everybody's position on the tick it is going to use
    /// them -- one in forty, and none at all when the sky is clear.
    pub fn due(&mut self, dt: f32, raining: bool) -> bool {
        if !raining {
            // The clock does not run while it is dry, so the first
            // shower of a downpour is a shower and not a backlog.
            self.since = 0.0;
            return false;
        }
        self.since += dt;
        if self.since < RAIN_INTERVAL {
            return false;
        }
        // Not zeroed, for the same reason `Water::step` does not zero
        // its own: a server running a hair over its tick budget would
        // otherwise lose the remainder every time and drift slow.
        self.since = (self.since - RAIN_INTERVAL).min(RAIN_INTERVAL);
        true
    }

    /// One shower. Returns the cells it deepened and what each is now, for
    /// the caller to tell the flow and the clients.
    pub fn fall(&mut self, world: &dyn BlockWorld, around: &[(i32, i32, i32)]) -> Vec<(Cell, BlockId)> {
        let mut wetted = Vec::new();
        let span = (RAIN_RADIUS * 2 + 1) as u32;
        for &(px, py, pz) in around {
            for _ in 0..DROPS_PER_PLAYER {
                let x = px + self.rng.below(span) as i32 - RAIN_RADIUS;
                let z = pz + self.rng.below(span) as i32 - RAIN_RADIUS;
                let Some(cell) = Self::where_the_drop_lands(world, x, py, z) else {
                    continue;
                };
                // Two cells in one shower can be the same cell, and one
                // of them would then be deciding from a depth that is
                // already stale. Cheap to rule out at four drops.
                if wetted.iter().any(|(wet, _)| *wet == cell) {
                    continue;
                }
                let Some(block) = world.block(cell.0, cell.1, cell.2) else {
                    continue;
                };
                let here = fluid::depth(block);
                let added = fluid::rain_transfer(here);
                if added == 0 || !Self::standing(world, cell, here) {
                    continue;
                }
                let block = fluid::with_depth(here + added);
                world.set(cell.0, cell.1, cell.2, block);
                wetted.push((cell, block));
            }
        }
        wetted
    }

    /// Where a drop falling down this column lands, if it lands in
    /// water.
    ///
    /// Walks down from the sky and stops at the first cell that is
    /// either water -- rain -- or something that blocks the sky -- a
    /// roof, and no rain. Air, tall grass and leaves are neither, so
    /// rain falls through a canopy and not through a plank floor, which
    /// is the same answer `climate::has_roof` gives a player standing
    /// there. Two rules for what a roof is would be a game that shelters
    /// a pond in a place it shelters nobody.
    fn where_the_drop_lands(world: &dyn BlockWorld, x: i32, from_y: i32, z: i32) -> Option<Cell> {
        let top = (from_y + RAIN_ABOVE).min(CHUNK_SIZE_Y as i32 - 1);
        let bottom = (from_y - RAIN_BELOW).max(0);
        for y in (bottom..=top).rev() {
            // An unloaded cell is not rained on. Guessing here would be
            // rain landing on terrain that has not been generated yet.
            let block = world.block(x, y, z)?;
            if is_liquid(block) {
                return Some((x, y, z));
            }
            if blocks_the_sky(block) {
                return None;
            }
        }
        None
    }

    /// Is this water standing rather than running?
    ///
    /// **The whole of what keeps a pond drainable**, and it is exactly
    /// the question `flow_one` asks: has this cell anywhere to send what
    /// it holds? If it has, the sky leaves it alone, so every cell of a
    /// pond that is emptying through a cut is out of the rain's reach
    /// until it has finished emptying. Six reads, on a cell the sky has
    /// already decided to rain on, a few times a second.
    ///
    /// An unloaded neighbour counts as somewhere the water might go, and
    /// therefore as a refusal. Rain is the one thing here that makes
    /// water rather than moving it, so where the rules are unsure it
    /// does nothing.
    fn standing(world: &dyn BlockWorld, (x, y, z): Cell, here: u8) -> bool {
        match world.block(x, y - 1, z) {
            None => return false,
            Some(under) => {
                if Water::holds_water(under) && fluid::fall_transfer(here, fluid::depth(under)) > 0 {
                    return false;
                }
            }
        }
        for (dx, dz) in SIDES {
            match world.block(x + dx, y, z + dz) {
                None => return false,
                Some(side) => {
                    if Water::holds_water(side)
                        && fluid::level_transfer(here, fluid::depth(side)) > 0
                    {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// Winter closing a bay, and summer opening it again.
///
/// ## Why there is anything here at all
///
/// The generator lays ice where water never thaws (`worldgen::freezes`,
/// `season::water_never_thaws`), and that is all it can honestly lay: a
/// chunk is rebuilt from the seed whenever it is loaded, so anything it
/// decides is decided for the life of the world. Before this existed the
/// generator drew the line at the *yearly mean* instead, which froze every
/// pond in the north for ever while the player's own thermometer read
/// twenty degrees in July -- two temperatures for one place, which is the
/// bug this file's half of the fix answers.
///
/// The other half is the season, and a season needs a clock. So: the world
/// owns the permafrost and this owns the year. A bay at sixty degrees is
/// open water in July, freezes over in the winter, and opens again -- and a
/// player who wants the far shore in February walks and in July rows. That
/// is the decision the old permanent ice was not.
///
/// ## What freezes, and what does not
///
/// **The lid on standing water and nothing else**, in both directions:
///
/// * A cell of water full to the brim (`fluid::SOURCE_DEPTH`) with air over
///   it freezes, **an eighth at first** (`ice::sheet`) and then a layer at a
///   time as the cold stays, to a block. Full, because a trickle an eighth
///   deep is a film running over the ground rather than a surface to stand
///   on, and a lid on one would be a sheet of ice a player falls through into
///   nothing.
/// * A cell of ice -- a sheet or a block -- with air over it and something
///   under it thins a layer at a time as the cold goes, and its last eighth
///   thaws back into a full cell of water.
///
/// The two are deliberately each other's inverse, which is what makes the
/// mechanic reversible: everything it can freeze it can thaw, and every
/// cell it thaws is one it would freeze again in November. Ice with a block
/// over it is never touched, which is also how a player keeps some: an ice
/// store with a roof on it is theirs, and an ice bridge over a lake is a
/// *winter* bridge. That is the mechanic rather than a hole in it.
///
/// Rejected: **thawing only ice with water under it.** It sounds safer --
/// it could never touch anything a player laid on dry ground -- and it is
/// not reversible: a pond one cell deep freezes (water, air over it) and
/// then has rock under its ice, so it would be frozen for the rest of the
/// world's life. A rule that can make a state it cannot unmake is the bug
/// this whole change is fixing, one cell smaller.
///
/// Rejected: **melting into air.** Ice would vanish rather than become
/// water, which is a block a player could have carried turning into
/// nothing, and it would quietly drain a lake by one layer a year.
///
/// ## Patches, layers, and what moves the line
///
/// "Make ice form in patches, whole areas, not single dots. Ice formation
/// must depend on temperature, terrain, surrounding structures and fire
/// nearby. Ice must form in layers that grow with time to a full block."
///
/// **How thick ice is is a number the cold gives** (`ice::target_eighths`),
/// from how many degrees a cell is under the freezing line, and the frost
/// moves each cell one eighth towards it a visit. Nothing is kept in a cell
/// but its thickness, which is in its id; a winter that deepens thickens the
/// ice, and a spring is the same arithmetic backwards. **How far under the
/// line a cell is** is the season's (`season::water_freeze_margin_c`) plus
/// what the place does to it, each a few degrees (below):
///
/// * **A smooth field of cold** (`ice::cold_field`), fixed by the world's
///   seed: where it is high a bay freezes first and thickest. This is what
///   makes ice come in patches -- cells a day apart in freezing are
///   neighbours -- and the seed is what makes them the same patches every
///   winter.
/// * **Terrain**: the water's depth (shallows first, a deep lake a hard frost
///   later), the banks round the cell (a cove has five and an open bay none:
///   still, shallow water against something that holds the ice), and moving
///   water (a stream carries its warmth away, "flowing rivers later").
/// * **Structures and trees**: what fills the two layers over a cell, three
///   cells out, shelters it from the wind -- a pond in a wood or in the lee
///   of a house skins over on a night the open lake does not.
/// * **Fire**: a burning thing within four cells takes off up to twelve
///   degrees of cold, in a slope to nothing at the edge, so a campfire at the
///   waterside keeps its own corner open and thaws ice that was there.
///
/// **Water starts to freeze only against something**: a bank, or ice within
/// two cells (`NUCLEUS_REACH`). Ice therefore grows from the shore and from
/// itself and never from nothing -- a freckle in the middle of open water is
/// the thing the old rule made -- and every cell a visit works offers its
/// eight neighbours the same step in the same pass (`cluster`), so a front
/// that has a cell to cross crosses it.
///
/// Rejected: **a timer in each cell**, "frozen since". A second store beside
/// the blocks, to save and to lose to an unloaded chunk, for a number the
/// season already says; and a thaw would have to run it backwards.
/// Rejected: **spreading by a flood fill from each frozen cell.** It is the
/// obvious way to make a patch and it is unbounded work in one tick (a lake
/// is thousands of cells) and a front that moves at the speed of the
/// server's tick rather than the cold's.
///
/// ## What it costs
///
/// A pass every [`FROST_INTERVAL`] over [`COLUMNS_PER_PLAYER`] columns
/// picked at random within [`FROST_RADIUS`] of each player -- the shape
/// [`Rainfall`] uses and for its reasons: work proportional to where the
/// players are rather than to how much world has ever existed, and never
/// more than a fixed handful of reads a tick whatever the world is doing.
///
/// **Random columns rather than a sweep of the loaded ones.** A sweep is
/// the obvious way and it is the expensive one: it is proportional to the
/// render distance squared, it costs the same on the day nothing changes,
/// and it lands every cell of a bay in one tick -- a lake that turns white
/// in a single frame, which is not a season. Sampling covers a bay in
/// proportion to its size, so the ice closes over a few minutes of the
/// autumn and the player watches it happen.
///
/// **And the ice does not flicker at the shore.** The line the decision is
/// made on moves with `season::ambient_offset_c`, a cosine over the whole
/// year and nothing else -- no hour in it, no weather, no noise -- so a
/// column crosses it twice a year rather than twice a day. What could still
/// twitch is a column sitting exactly on it, which is why ice stays as thick
/// as the cold *and half a degree more* would make it
/// (`ice::THAW_MARGIN_C`): the freeze and the thaw are a hair apart, and a
/// column on the line stays whichever it already was.
pub struct Frost {
    since: f32,
    rng: Rng,
    /// How far from a player the frost reaches, in blocks: `FROST_RADIUS`
    /// until the server says how far its players see (`reach_view`).
    radius: i32,
    /// The world's seed, which is what makes the patches of cold the same
    /// ones in every winter (`ice::cold_field`).
    seed: u64,
}

/// How long between frost passes, in seconds.
///
/// **Two seconds, the rain's interval**, and for the same reason: it is
/// often enough that the player sees the ice creep and rare enough that the
/// per-player cost is a rounding error. A season is forty-five real minutes
/// at the default clock, so this is about thirteen hundred passes a season
/// -- the ice has a whole autumn to close, not a tick.
const FROST_INTERVAL: f32 = 1.0;

/// How many columns each player's neighbourhood is offered a pass.
///
/// A hundred and twenty-eight, which with [`FROST_INTERVAL`] is the whole
/// of the pace. The square of [`FROST_RADIUS`] holds thirty-seven thousand
/// columns, and **a column that is water offers its eight neighbours as
/// well** (`Frost::cluster`), so a cell of a bay is looked at about nine times
/// as often as the sampling alone would reach it: once in half a minute,
/// which is what lets a sheet thicken by an eighth a visit and still be a
/// block of ice within five minutes of a hard frost, and a whole season
/// (forty-five) a winter.
///
/// What it costs is the walk down each column, which stops at the first
/// thing that blocks the sky: about thirty-four cached block reads, so a
/// hundred and twenty-eight of them a second is four thousand reads -- a
/// third of what the flow simulation alone is budgeted
/// (`simulation::DEFAULT_TICK_BUDGET`, twenty times a second) -- and, for a
/// cell of water in the winter, the few hundred reads of what moves its line
/// (`Frost::work`).
const COLUMNS_PER_PLAYER: usize = 128;

/// The most columns one player is offered a pass, whatever the reach: two
/// thousand and forty-eight, which covers twenty-four chunks of view at the
/// near pace. About seventy thousand cached reads a second -- more than the
/// frost used to spend and still a few milliseconds of a core in a second.
const MAX_COLUMNS_PER_PLAYER: usize = 2048;

/// How far a column's own freezing line is moved, on the generator's 0..1
/// climate scale: up to a sixtieth either way, about a degree.
///
/// **A grain finer than the patches** (`ice::cold_field`) so that the edge
/// of one is ragged by a cell or two and holds still from one pass to the
/// next, rather than a clean contour of the noise. It used to be the whole
/// of what made ice a front.
const COLUMN_JITTER: f32 = 1.0 / 60.0;

/// A column's fixed nudge to its freezing line, in `-COLUMN_JITTER ..
/// COLUMN_JITTER`.
fn column_jitter(x: i32, z: i32) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    ((h >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0) * COLUMN_JITTER
}

/// How far from a player ice forms, in blocks. Twice the rain's, because a
/// player sees much further than the rain they are standing in: a bay that
/// froze only within forty-eight blocks would have a visible white circle
/// round the player, moving with them.
const FROST_RADIUS: i32 = 96;

/// How far above and below a player a surface is looked for. The rain's
/// bounds, for the rain's reason.
const FROST_ABOVE: i32 = 32;
const FROST_BELOW: i32 = 32;

/// How far from a frozen cell, in blocks, a cell of open water may start to
/// freeze: **the reach of a crystal**. Two, so that the front of a closing
/// bay moves two cells a visit and not one, and an edge is as ragged as the
/// cold field's and not as straight as a ruler.
const NUCLEUS_REACH: i32 = 2;

/// The eight cells round one, in a fixed order: the order a cluster is worked
/// in, which is what lets a front run a cell or two inside one visit.
const RING: [(i32, i32); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

impl Default for Frost {
    fn default() -> Self {
        Self::new()
    }
}

impl Frost {
    pub fn new() -> Self {
        Self::for_world(0)
    }

    /// The frost of the world with this seed: random columns off the clock,
    /// and patches of cold off the seed.
    pub fn for_world(seed: u64) -> Self {
        Self { since: 0.0, rng: Rng::from_clock(), radius: FROST_RADIUS, seed }
    }

    /// Reaches as far as a player is sent chunks, `view_chunks` of them.
    ///
    /// **The square was visible** ("лёд появляется в радиусе квадрата от
    /// игрока со времени"): ninety-six blocks is six chunks, and a player
    /// sees twenty-four. Everything past the square stayed open water while
    /// the square filled in, so a frozen bay had a straight white edge a
    /// hundred blocks out that walked along with the player. The frost now
    /// covers every chunk a player is sent, and offers columns in proportion
    /// to the area (`columns_for`), so the far water freezes at the pace the
    /// near water does and there is no edge to see.
    pub fn reach_view(&mut self, view_chunks: i32) {
        self.radius = (view_chunks.max(1) * primitive_shared::types::CHUNK_SIZE_X as i32).max(FROST_RADIUS);
    }

    /// Columns a pass offers each player at this reach: `COLUMNS_PER_PLAYER`
    /// per `FROST_RADIUS` square of area, so the pace a column is visited at
    /// is the same at any reach -- capped, because a server told to send
    /// sixty-four chunks should not spend a core on ice.
    fn columns_for(radius: i32) -> usize {
        let scale = (f64::from(radius) / f64::from(FROST_RADIUS)).powi(2);
        ((COLUMNS_PER_PLAYER as f64 * scale) as usize).clamp(COLUMNS_PER_PLAYER, MAX_COLUMNS_PER_PLAYER)
    }

    /// The same, repeatable, for tests.
    pub fn seeded(seed: u64) -> Self {
        Self { since: 0.0, rng: Rng::seeded(seed), radius: FROST_RADIUS, seed }
    }

    /// Has enough time passed for another pass?
    ///
    /// Separate from `pass` for `Rainfall::due`'s reason: the tick loop
    /// pays for collecting everybody's position only on the tick it is
    /// going to use them, which is one in forty.
    pub fn due(&mut self, dt: f32) -> bool {
        self.since += dt;
        if self.since < FROST_INTERVAL {
            return false;
        }
        // Not zeroed, so a server running a hair over its tick budget does
        // not lose the remainder every time and drift slow.
        self.since = (self.since - FROST_INTERVAL).min(FROST_INTERVAL);
        true
    }

    /// One pass. Returns the cells it froze, thickened, thinned or thawed.
    ///
    /// `climate` answers the generator's 0..1 warmth at a cell and
    /// `latitude` the degrees north of a row -- both handed in rather than
    /// read off a generator here, because this file knows nothing about
    /// worldgen and because the tests need a climate they can choose. They
    /// are the same two questions `climate::Ambient` asks of the world,
    /// which is what keeps the ice and the thermometer one answer.
    pub fn pass(
        &mut self,
        world: &dyn BlockWorld,
        around: &[(i32, i32, i32)],
        world_time: f32,
        climate: impl Fn(i32, i32, i32) -> f32,
        latitude: impl Fn(i32) -> Option<f32>,
    ) -> Vec<BlockChange> {
        let mut changed = Vec::new();
        let radius = self.radius;
        let span = (radius * 2 + 1) as u32;
        let columns = Self::columns_for(radius);
        for &(px, py, pz) in around {
            for _ in 0..columns {
                let x = px + self.rng.below(span) as i32 - radius;
                let z = pz + self.rng.below(span) as i32 - radius;
                let Some((cell, block)) = Self::surface(world, x, py, z) else {
                    continue;
                };
                // **The climate is asked once for a cluster**: eight cells
                // beside one are the same place to the generator's noise, and
                // the column's own grain is added to each (`column_jitter`).
                let warmth = climate(cell.0, cell.1, cell.2);
                let swing = season::seasonal_swing(latitude(z));
                self.cluster(world, cell, block, warmth, world_time, swing, &mut changed);
            }
        }
        changed
    }

    /// One cell the sampling chose and the eight beside it, **so that ice is
    /// worked in patches and not in dots**: whatever a visit finds to do at
    /// a cell it offers to the cells round it, in the same pass and the same
    /// order, and a front of ice that has a cell to cross crosses it.
    #[allow(clippy::too_many_arguments)]
    fn cluster(
        &self,
        world: &dyn BlockWorld,
        centre: Cell,
        block: BlockId,
        warmth: f32,
        world_time: f32,
        swing: f32,
        changed: &mut Vec<BlockChange>,
    ) {
        self.work(world, centre, block, warmth, world_time, swing, changed);
        for (dx, dz) in RING {
            let cell = (centre.0 + dx, centre.1, centre.2 + dz);
            let Some(block) = Self::at_level(world, cell) else {
                continue;
            };
            self.work(world, cell, block, warmth, world_time, swing, changed);
        }
    }

    /// What is in this cell, if it is one the frost acts on: a full cell of
    /// water or ice with the sky over it, **on the same level as the cell a
    /// visit began at**. Two reads, where `surface` walks a column: a
    /// neighbour a level up or down is another surface, which is its own
    /// column's turn.
    fn at_level(world: &dyn BlockWorld, (x, y, z): Cell) -> Option<BlockId> {
        let block = world.block(x, y, z)?;
        let ours = ice::eighths(block).is_some() || (is_liquid(block) && fluid::depth(block) >= fluid::SOURCE_DEPTH);
        if !ours {
            return None;
        }
        if ice::eighths(block).is_some() && world.block(x, y - 1, z).is_none_or(|under| under == BLOCK_AIR) {
            return None; // never a sheet hanging in the air (`surface`)
        }
        match world.block(x, y + 1, z) {
            Some(above) if !blocks_the_sky(above) => Some(block),
            _ => None,
        }
    }

    /// What one cell becomes this pass, if anything: frozen, thickened by an
    /// eighth, thinned by one, or thawed into water; and written, and told.
    ///
    /// **One step at a time**, and towards what the cold says
    /// (`ice::target_eighths`): a sheet an eighth thinner than the cold wants
    /// gains an eighth, one that is thicker than it wants -- by more than the
    /// margin that keeps a cell on the line from strobing -- loses one, and
    /// none of them is a decision about the whole winter. Water starts only
    /// where there is something to start from: a bank to freeze to, or a
    /// frozen cell within [`NUCLEUS_REACH`].
    #[allow(clippy::too_many_arguments)]
    fn work(
        &self,
        world: &dyn BlockWorld,
        cell: Cell,
        block: BlockId,
        warmth: f32,
        world_time: f32,
        swing: f32,
        changed: &mut Vec<BlockChange>,
    ) {
        let current = ice::eighths(block).unwrap_or(0);
        let jitter = column_jitter(cell.0, cell.2);
        let mean = warmth + jitter;
        // **The generator's ice is the generator's**: a lake it froze for the
        // whole year (`season::water_never_thaws`) is permafrost, and the
        // frost has no business thinning it in July -- it was laid because
        // nothing here thaws it.
        if block == BLOCK_ICE && season::water_never_thaws(mean, swing) {
            return;
        }
        let line = season::water_freeze_margin_c(warmth, world_time, swing) - jitter * season::CLIMATE_SPAN_C;
        // **Nothing to read when nothing could happen**: water that would
        // not freeze with every bias in its favour is left without reading
        // a block round it, which is every cell of a lake in the summer.
        if current == 0 && line + ice::MOST_COLD_C <= 0.0 {
            return;
        }
        let shore = Self::banks(world, cell);
        let nucleus = shore > 0 || Self::frozen_near(world, cell);
        let mut bias = ice::PATCH_C * ice::cold_field(self.seed, cell.0, cell.2)
            + Self::terrain_c(world, cell, shore)
            + Self::shelter_c(world, cell);
        // The fire is read last, and only for a cell it could change: for
        // open water that would not freeze without it there is nothing for
        // it to take away.
        let before = (line + bias, current);
        let wants_without_fire = ice::target_eighths(before.0);
        if current == 0 && (wants_without_fire == 0 || !nucleus) {
            return;
        }
        bias -= Self::fire_c(world, cell);
        let margin = line + bias;
        let (grow, keep) = (ice::target_eighths(margin), ice::target_eighths(margin + ice::THAW_MARGIN_C));
        let next = if current < grow && (current > 0 || nucleus) {
            current + 1
        } else if current > keep {
            current - 1
        } else {
            return;
        };
        let id = if next == 0 { fluid::with_depth(fluid::SOURCE_DEPTH) } else { ice::sheet(next) };
        world.set(cell.0, cell.1, cell.2, id);
        changed.push(BlockChange { global_x: cell.0, global_y: cell.1, global_z: cell.2, block_id: id });
    }

    /// How many of the eight cells round this one are a bank, a wall, a pier
    /// or anything but water and ice at the same level: **the shore**, which
    /// is where ice starts, and the number of banks round a cove.
    fn banks(world: &dyn BlockWorld, (x, y, z): Cell) -> u32 {
        RING.iter()
            .filter(|&&(dx, dz)| {
                world.block(x + dx, y, z + dz).is_some_and(|b| {
                    !(is_liquid(b) || ice::eighths(b).is_some())
                        // A tuft or a reed standing in the shallows is not a
                        // bank: the water is in the same cell as it.
                        && !can_be_displaced_by_falling(b)
                })
            })
            .count() as u32
    }

    /// Is there ice within [`NUCLEUS_REACH`] cells, on this level?
    fn frozen_near(world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
        for dx in -NUCLEUS_REACH..=NUCLEUS_REACH {
            for dz in -NUCLEUS_REACH..=NUCLEUS_REACH {
                if (dx, dz) != (0, 0) && world.block(x + dx, y, z + dz).is_some_and(|b| ice::eighths(b).is_some()) {
                    return true;
                }
            }
        }
        false
    }

    /// What the water itself does to its line, in degrees: how deep it is,
    /// whether it is a cove or open, and whether it is moving. See `ice`.
    fn terrain_c(world: &dyn BlockWorld, (x, y, z): Cell, banks: u32) -> f32 {
        // How deep, counted from this cell down: the cell itself, and the
        // water under it.
        let mut depth = 1;
        while depth < ice::DEEP_CELLS && world.block(x, y - depth as i32, z).is_some_and(is_liquid) {
            depth += 1;
        }
        let mut c = ice::depth_c(depth);
        c += if banks == 0 { ice::OPEN_WATER_C } else { (banks as f32 * ice::SHORE_C).min(ice::SHORE_MAX_C) };
        // Moving water: a side that is water and not a full cell is a film
        // running or a pool filling.
        let moving = SIDES.iter().any(|&(dx, dz)| {
            world
                .block(x + dx, y, z + dz)
                .is_some_and(|b| is_liquid(b) && fluid::depth(b) < fluid::SOURCE_DEPTH)
        });
        if moving {
            c += ice::MOVING_WATER_C;
        }
        c
    }

    /// Shelter from the wind, in degrees: the cells in the two layers over
    /// this one, three cells out each way, that a tree, a wall, a hut or a
    /// high bank fills, as a share of the forty it takes to be wholly
    /// sheltered. **Leaves count and the sky's own blockers count**: a pond in
    /// a wood skins over on a night the lake beside it does not.
    fn shelter_c(world: &dyn BlockWorld, (x, y, z): Cell) -> f32 {
        let mut filled = 0u32;
        for dy in 1..=2 {
            for dx in -3..=3 {
                for dz in -3..=3 {
                    if let Some(b) = world.block(x + dx, y + dy, z + dz) {
                        filled += u32::from(blocks_the_sky(b) || primitive_shared::types::is_leafy(b));
                    }
                }
            }
        }
        ice::SHELTER_MAX_C * (filled as f32 / 40.0).min(1.0)
    }

    /// What the nearest fire takes off the cold, in degrees: a burning thing
    /// within [`ice::FIRE_REACH`] cells, a layer below to two above this one
    /// (`ice::fire_warms_c`). The hottest of them, not the sum -- two
    /// campfires are not twice as warm as one at the water's edge, they are
    /// two fires.
    fn fire_c(world: &dyn BlockWorld, (x, y, z): Cell) -> f32 {
        let reach = ice::FIRE_REACH;
        let mut most = 0.0f32;
        for dy in -1..=2 {
            for dx in -reach..=reach {
                for dz in -reach..=reach {
                    let Some(b) = world.block(x + dx, y + dy, z + dz) else {
                        continue;
                    };
                    let heat = ice::heat_of(b);
                    if heat > 0.0 {
                        let distance = ((dx * dx + dz * dz + dy * dy) as f32).sqrt();
                        most = most.max(ice::fire_warms_c(heat, distance));
                    }
                }
            }
        }
        most
    }

    /// The cell in this column the frost may act on: the first thing under
    /// the sky that is either a full cell of water or a cell of ice -- a
    /// sheet or a block -- with something under it.
    ///
    /// Walks down from the sky exactly as a raindrop does
    /// (`Rainfall::where_the_drop_lands`), and stops at the first cell that
    /// blocks the sky -- so ice under a roof is never touched, which is how
    /// an ice store is kept, and a pond under a canopy still freezes.
    fn surface(world: &dyn BlockWorld, x: i32, from_y: i32, z: i32) -> Option<(Cell, BlockId)> {
        let top = (from_y + FROST_ABOVE).min(CHUNK_SIZE_Y as i32 - 1);
        let bottom = (from_y - FROST_BELOW).max(0);
        for y in (bottom..=top).rev() {
            // An unloaded cell is left alone: guessing here would be ice
            // forming on terrain nobody has generated.
            let block = world.block(x, y, z)?;
            if ice::eighths(block).is_some() {
                // Never a sheet hanging in the air: something has to hold
                // it, or a thaw drops a hole into whatever is below.
                return world
                    .block(x, y - 1, z)
                    .filter(|&under| under != BLOCK_AIR)
                    .map(|_| ((x, y, z), block));
            }
            if is_liquid(block) {
                return (fluid::depth(block) >= fluid::SOURCE_DEPTH).then_some(((x, y, z), block));
            }
            if blocks_the_sky(block) {
                return None;
            }
        }
        None
    }
}

/// Would a client draw these two cells differently?
///
/// Every depth is drawn at its own height (`fluid::surface_height`), so
/// any change of the block is a change on screen -- water arriving,
/// leaving, or settling by an eighth. This used to answer "only
/// arriving or leaving", when all depths drew alike; it is kept as a
/// function, next to the reasoning in `set`, because it is the one
/// place the filter would come back if that were ever true again.
#[inline]
fn visibly_different(before: Option<BlockId>, after: BlockId) -> bool {
    match before {
        // Nothing known about the cell -- say yes and let the client
        // sort it out when the chunk lands.
        None => true,
        Some(before) => before != after,
    }
}

impl CellMechanic for Water {
    fn name(&self) -> &'static str {
        "water"
    }

    fn on_block_changed(&mut self, gx: i32, gy: i32, gz: i32) {
        self.push((gx, gy, gz));
        self.wake((gx, gy, gz));
        // ...and the four cells beside the one *above* this, which is
        // the group `wake` leaves out on purpose. A block appearing or
        // going here changes whether their water still has a floor under
        // it -- and a cell that has lost its floor has somewhere to fall
        // that it had no way of hearing about. Only a real block edit
        // can do that; water never can, because water cannot put stone
        // anywhere. So it is paid for here and not on every eighth that
        // moves.
        //
        // This is the entry that dries a stream up when the player digs
        // the floor out from under it, and it has a test by that name.
        for (dx, dz) in SIDES {
            self.push((gx + dx, gy + 1, gz + dz));
        }
    }

    fn take_carried(&mut self) -> Vec<Carried> {
        std::mem::take(&mut self.carried)
    }

    fn step(&mut self, world: &dyn BlockWorld, dt: f32, budget: usize) -> Vec<BlockChange> {
        self.since_step += dt;
        if self.since_step < FLOW_INTERVAL {
            return Vec::new();
        }
        // Not zeroed: a server running a hair over its tick budget would
        // otherwise lose the remainder every time and drift slow.
        // Clamped, because a server that has stalled for a second must
        // not then run five steps in five ticks to catch up -- the water
        // would visibly lurch.
        self.since_step = (self.since_step - FLOW_INTERVAL).min(FLOW_INTERVAL);

        let started = std::time::Instant::now();
        let mut changes = Vec::new();
        let take = budget.min(self.queue.len());
        if take < self.queue.len() {
            self.nearest_first(take);
        }
        for _ in 0..take {
            let Some(cell) = self.queue.pop_front() else {
                break;
            };
            self.queued.remove(&cell);
            self.flow_one(world, cell, &mut changes);
        }

        // ...and, far less often, the cells that stopped at the edge of
        // the loaded world.
        self.steps_since_retry += 1;
        if self.steps_since_retry >= RETRY_AFTER_STEPS {
            self.steps_since_retry = 0;
            for _ in 0..budget.min(self.stalled.len()) {
                let Some(cell) = self.stalled.pop_front() else {
                    break;
                };
                self.stalled_set.remove(&cell);
                self.retry_one(world, cell);
            }
        }

        // ...then a few sheets levelled, once the step's flowing is done,
        // so what they write is looked at by the next step's.
        //
        // **Only from a cell the flow has finished with.** A cell still on
        // the flow's queue is part of water that is still running, and the
        // neighbour rules are already levelling it faster than a pass over
        // the sheet would -- walking its sheet then is two hundred reads to move
        // what the next step moves anyway. Measured on the reference spill:
        // 58,229 reads and 3,293 writes levelling from every cell as it came
        // up, 48,576 and 2,706 with this rule. Such a
        // cell goes to the back of the list rather than off it, and the
        // look is bounded (`SHEET_LOOKS`) so a flood that keeps every cell
        // busy costs a few set lookups a step and nothing more.
        let (mut levelled, mut looked) = (0, 0);
        while levelled < self.sheets_per_step && looked < SHEET_LOOKS {
            let Some(cell) = self.unlevelled.pop_front() else {
                break;
            };
            looked += 1;
            // Already taken off by a sheet levelled from another of its
            // cells: nothing to do, and nothing spent.
            if !self.unlevelled_set.contains(&cell) {
                continue;
            }
            if self.queued.contains(&cell) {
                self.unlevelled.push_back(cell);
                continue;
            }
            self.unlevelled_set.remove(&cell);
            self.level_one(world, cell, &mut changes);
            levelled += 1;
        }

        // ...and the films whose time is up.
        if self.soaks {
            self.clock += FLOW_INTERVAL;
            let mut looked = 0;
            while looked < budget && self.thin.front().is_some_and(|&(_, due)| due <= self.clock) {
                let Some((cell, _)) = self.thin.pop_front() else {
                    break;
                };
                self.thin_set.remove(&cell);
                looked += 1;
                if self.queued.contains(&cell) {
                    // Still being worked on: it has not stood as a film for
                    // any time at all yet. Its time starts again.
                    self.thin_set.insert(cell);
                    self.thin.push_back((cell, self.clock + SOAK_SECONDS));
                } else if let Some(left) = Self::soaks_away(world, cell) {
                    // `set` puts what is left back on the clock, if any is.
                    self.set(world, cell, left, &mut changes);
                }
            }
        }
        self.since_report.0 += 1;
        self.since_report.1 += take as u64;
        self.since_report.2 = self.since_report.2.max(started.elapsed().as_micros());
        changes
    }

    fn pending(&self) -> usize {
        Water::pending(self)
    }

    fn near(&mut self, players: &[(i32, i32, i32)]) {
        self.near.clear();
        self.near.extend_from_slice(players);
    }

    /// What is waiting, and what the flow has done since the last report:
    /// the one place a server's water can be seen working rather than
    /// guessed at. "active" is the flow's queue and the sheets not yet
    /// found level -- the cells the simulation is spending anything on;
    /// every other cell of water in the world is asleep and costs nothing.
    fn report(&mut self) -> String {
        let (steps, examined, worst) = std::mem::take(&mut self.since_report);
        format!(
            "water: {} active ({} flowing, {} sheets), {} at a border, {} films | since last: {steps} steps, {examined} cells, worst step {worst} us",
            self.pending(),
            self.queue.len(),
            self.unlevelled_set.len(),
            self.stalled.len(),
            self.thin.len(),
        )
    }
}

// ---- a vessel knocked over ----
//
// **"сделай небольшое подтопление при уничтожении бочки с водой"**: a
// barrel of water broken used to lose its water with its staves, and a jug
// of water set down and knocked over came back full. Now what they held is
// on the floor, spreads a little, and goes.
//
// **Three ways the water could have gone, and why this one:**
//
// * *Nowhere* -- what it did. The one way a barrel of river water is
//   destroyed without anything happening, and the one thing a player
//   filling a barrel indoors is never made to think about.
// * *Water handed to the flow and left there.* The flow conserves water to
//   the eighth and levels only a difference of two (`fluid::level_transfer`),
//   so a spill spread thin is a film of single eighths that never moves
//   again -- a permanent puddle on a plank floor from one broken barrel, and
//   a house that floods a little more with every one.
// * *Written, flowed and then dried* (chosen). The spill is real water for
//   the flow to move -- down a step, into a hole, out of a doorway -- and
//   the place it was spilled remembers it for `SPILL_DRIES_SECONDS`, after
//   which whatever is still standing shallow round it soaks away. Nothing is
//   a source and nothing is refilled, so a spill is finite twice over: in
//   what it is written as, and in how long any of it is left.
//
// Only shallow water that is not part of anything deeper dries: a spill that
// ran into a pond is the pond's now, and a lake's shallow shore beside a
// broken barrel is not taken with it (`dries_away`).

/// Eighths of a cell a jug of water is when it is spilled.
///
/// **Two, which is not a jug's volume and is not meant to be.** An eighth is
/// the smallest water the world holds, and it is 125 litres of a metre cube;
/// a jug is a few. A spill scaled honestly would be nothing at all, which is
/// the complaint. Two eighths a jug makes a full barrel (`BARREL_JUGS`) a
/// floor of water round it -- the "small flooding" asked for -- and a jug a
/// wet patch the size of its cell.
pub const SPILL_EIGHTHS_PER_JUG: u32 = 2;

/// The most a single spill writes, however much it held: two cells' worth.
pub const SPILL_MAX_EIGHTHS: u32 = 2 * fluid::SOURCE_DEPTH as u32;

/// How far from the vessel's cell a spill is written, in steps along the
/// floor. Two: the cell, the ring round it and the ring round that.
pub const SPILL_REACH: i32 = 2;

/// The most a spill writes into any one cell, in eighths: an ankle of water,
/// which is a spill and not a pool.
const SPILL_CELL_EIGHTHS: u8 = 3;

/// How long a spill stands before what is left of it soaks away, in seconds.
///
/// A minute and a half: long enough to see the water run and to step in it,
/// short enough that nobody comes back to a flooded room.
pub const SPILL_DRIES_SECONDS: f32 = 90.0;

/// The deepest water a drying spill takes, in eighths. A spill is written at
/// most `SPILL_CELL_EIGHTHS` a cell, and water that has gathered deeper than
/// that has found a hollow and is a pond.
const DRIES_AT_OR_BELOW: u8 = SPILL_CELL_EIGHTHS;

/// Writes `eighths` of water out from `at` -- the cell a vessel stood in,
/// which is empty now -- across the floor, and returns the cells written.
///
/// Breadth first along cells that are empty air, never through a wall, and
/// only onto a floor: a cell over nothing is passed through, not written as
/// water hanging in the air. Each cell takes at most `SPILL_CELL_EIGHTHS`,
/// the nearest first, so a jug wets its own cell and a barrel reaches the
/// rings round it. What does not fit within `SPILL_REACH` is not written: a
/// spill has a size, and it is this.
pub fn spill(world: &dyn BlockWorld, at: Cell, eighths: u32) -> Vec<(Cell, BlockId)> {
    let mut left = eighths.min(SPILL_MAX_EIGHTHS);
    let mut written = Vec::new();
    let open = |(x, y, z): Cell| world.block(x, y, z).is_some_and(is_air);
    let floored = |(x, y, z): Cell| world.block(x, y - 1, z).is_some_and(|below| !can_be_displaced_by_falling(below));
    if left == 0 || !open(at) {
        return written;
    }
    let mut seen = HashSet::from([at]);
    let mut ring = vec![at];
    for step in 0..=SPILL_REACH {
        let mut next = Vec::new();
        for &cell in &ring {
            if left > 0 && floored(cell) {
                let depth = left.min(u32::from(SPILL_CELL_EIGHTHS)) as u8;
                let block = fluid::with_depth(depth);
                world.set(cell.0, cell.1, cell.2, block);
                written.push((cell, block));
                left -= u32::from(depth);
            }
            if step < SPILL_REACH {
                for (dx, dz) in SIDES {
                    let beside = (cell.0 + dx, cell.1, cell.2 + dz);
                    if open(beside) && seen.insert(beside) {
                        next.push(beside);
                    }
                }
            }
        }
        ring = next;
    }
    written
}

/// Should this cell round a spill soak away?
///
/// Shallow water with a floor under it, nothing on it, and nothing deeper
/// beside it: the thin end of a spill. Water on water is a column, and water
/// beside deeper water is the edge of a pond -- neither is a spill's to take.
fn dries_away(world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
    let Some(block) = world.block(x, y, z) else {
        return false;
    };
    let here = fluid::depth(block);
    if here == 0 || here > DRIES_AT_OR_BELOW {
        return false;
    }
    if world.block(x, y - 1, z).is_none_or(is_liquid) || world.block(x, y + 1, z).is_none_or(is_liquid) {
        return false;
    }
    SIDES
        .iter()
        .all(|(dx, dz)| world.block(x + dx, y, z + dz).is_some_and(|beside| fluid::depth(beside) <= DRIES_AT_OR_BELOW))
}

/// The spills standing in the world, and how long each has left.
///
/// **Not saved.** A server stopped with a spill on the floor comes back with
/// water that will not dry; it is a few eighths, in the one place a barrel
/// was broken, and a save format for it would outlive every spill it kept.
#[derive(Default)]
pub struct Spills {
    standing: Vec<(Cell, f32)>,
}

/// The most spills timed at once. Past it the oldest is dried at the next
/// pass: a player breaking barrels in a row is not owed a queue without end.
const MAX_SPILLS: usize = 256;

impl Spills {
    pub fn new() -> Self {
        Self::default()
    }

    /// A spill has been written at `at`.
    pub fn spilled(&mut self, at: Cell) {
        if self.standing.len() >= MAX_SPILLS {
            self.standing[0].1 = 0.0;
        }
        self.standing.push((at, SPILL_DRIES_SECONDS));
    }

    pub fn is_empty(&self) -> bool {
        self.standing.is_empty()
    }

    /// Advances every spill by `dt` and dries the ones whose time is up,
    /// returning the cells emptied.
    ///
    /// The neighbourhood dried is the one written, two rings further for
    /// what ran, and the level under it for what poured down a step.
    pub fn dry(&mut self, world: &dyn BlockWorld, dt: f32) -> Vec<(Cell, BlockId)> {
        let mut dried = Vec::new();
        let reach = SPILL_REACH + 2;
        let mut i = 0;
        while i < self.standing.len() {
            self.standing[i].1 -= dt;
            if self.standing[i].1 > 0.0 {
                i += 1;
                continue;
            }
            let ((ax, ay, az), _) = self.standing.swap_remove(i);
            for y in ay - 1..=ay {
                for x in ax - reach..=ax + reach {
                    for z in az - reach..=az + reach {
                        if dries_away(world, (x, y, z)) {
                            world.set(x, y, z, BLOCK_AIR);
                            dried.push(((x, y, z), BLOCK_AIR));
                        }
                    }
                }
            }
        }
        dried
    }
}

#[cfg(test)]
#[path = "water_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "water_walls_tests.rs"]
mod walls_tests;



#[cfg(test)]
#[path = "water_floors_tests.rs"]
mod floors_tests;
