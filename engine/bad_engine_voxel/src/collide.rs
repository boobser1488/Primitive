//! **What a box moving through a world of blocks walks into**: the walk over
//! the cells a region spans, the sweep along one axis, and the overlap tests
//! a collider settles with.
//!
//! The engine knows where the cells are and what to do with a box; it does
//! not know what a block's boxes *are*. A full cube is one box, a slab half
//! of one, a step two, a leaning trunk a stack of slices that stand out of
//! the cell it grew in -- and every one of those is the game's to say. So a
//! game hands its answer in as a [`BoxSource`], and the cells as [`Cells`]:
//! the client's chunk store and the server's world are two `Cells`, and the
//! one `BoxSource` they share is why the two cannot disagree about a wall.
//!
//! ## Why a trait the walk is generic over, and not a table or a call per box
//!
//! Weighed when this moved out of the game (Bad Engine step 7):
//!
//! * *A shape column in the block table, the boxes read out of it.* The
//!   table (`bad_engine_core::BlockTable`) holds one word a block, and a
//!   block's boxes depend on the cells round it (a step turns to the step
//!   behind it, a branch reaches for the wood beside it, snow drifts into a
//!   plant's cell): no column says that. The table may yet carry "empty /
//!   one whole cell / ask the game" to skip the call for the common cases;
//!   it would be its own change, measured on its own.
//! * *`dyn BoxSource`, one virtual call a cell.* A player's collider spans
//!   twelve cells and the ring round them, swept three times a frame and
//!   settled once more; a call the optimiser cannot see through, per cell, is
//!   the cost the light refused in step 6 for the same reason.
//! * **A trait both walks are generic over (chosen).** The game's answer is
//!   compiled into the walk exactly as it was when the walk was the game's
//!   -- *provided it is inlined into it*, which generic alone did not get:
//!   see the `#[inline(always)]` on [`for_each_box`].
//!   `physics_sweep_identity_tests::bench_fixed_walk` times the same walk
//!   before and after.
//!
//! Nothing here names a block but air.

use bad_engine_core::chunk::{BlockId, AIR};

/// A corner of a box, `[x, y, z]`, in whatever frame the cells are asked in.
pub type Corner = [f32; 3];

/// How much clearance a resolved collision leaves.
///
/// A sweep that puts the collider exactly against a face leaves the two
/// touching, and the next frame's overlap test then has to decide what
/// "exactly touching" means with numbers that have already been rounded
/// twice. A tenth of a millimetre is invisible and removes the question.
pub const CONTACT_SKIN: f32 = 1e-4;

/// Where the blocks are: a world, or a view of one.
///
/// A column at a time as well as a cell at a time, because a store keyed by
/// chunk pays a hash for every cell it is asked for; a collider spans four
/// columns and three cells of height, which is twelve hashes for four
/// chunks' worth of answer.
pub trait Cells {
    /// One column of cells, asked for once and read down.
    type Column<'a>: CellColumn
    where
        Self: 'a;
    /// The column at `(bx, bz)`, or nothing if it has not arrived.
    fn column(&self, bx: i32, bz: i32) -> Option<Self::Column<'_>>;
    /// The block in one cell, or nothing if its chunk has not arrived.
    fn block_at(&self, x: i32, y: i32, z: i32) -> Option<BlockId>;
}

/// A column of cells: the block at a height. Outside the world is air.
pub trait CellColumn {
    fn block(&self, y: i32) -> BlockId;
}

/// The region a walk was asked about.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub min: Corner,
    pub max: Corner,
}

impl Region {
    /// Whether a box reaches into the region across the ground (x and z):
    /// what a box standing out of a cell *beside* the region has to do to be
    /// handed over at all.
    #[inline]
    pub fn reaches_in(&self, lo: Corner, hi: Corner) -> bool {
        lo[0] < self.max[0] - CONTACT_SKIN && hi[0] > self.min[0] && lo[2] < self.max[2] - CONTACT_SKIN && hi[2] > self.min[2]
    }
}

/// What a block in a cell is to a body: its boxes.
///
/// The game's answer, and the only place it gives one. Each box comes with
/// whether it is **never stepped onto** -- a wall to the step-up, the settle
/// and the escape upward even where it is short enough to climb.
pub trait BoxSource {
    /// How far a block's boxes may stand out of their cell across the
    /// ground. The walk looks this far round the region, and hands each such
    /// cell over with `ring` set: only boxes that reach into the region from
    /// there matter ([`Region::reaches_in`]).
    const OVERHANG: f32;

    /// Hands every box of `block`, standing in `cell`, to `visit`. `near`
    /// answers the cells round it by offset, air where nothing has arrived.
    fn cell_boxes(
        &self,
        block: BlockId,
        cell: [i32; 3],
        ring: bool,
        region: &Region,
        near: impl Fn(i32, i32, i32) -> BlockId,
        visit: &mut impl FnMut(Corner, Corner, bool),
    );
}

/// Hands every box overlapping the region `min`..`max` to `visit`, with
/// whether it is never stepped onto.
///
/// Column by column rather than cell by cell ([`Cells`]). **Every collision
/// a collider has comes through here**, which is why the box itself is not
/// computed here: one shape written in one place ([`BoxSource`]) is the whole
/// of what a body believes it can walk into.
///
/// **And the ring of columns round the region**, [`BoxSource::OVERHANG`]
/// wide, for a block whose boxes stand out of the cell it is in: a body
/// whose collider was wholly in the cell beside one walked through it,
/// because that cell was all the walk looked at.
///
/// **`always`, here and on the game's `cell_boxes`**: the walk and the
/// answer have to be one loop body. Moved out of `physics.rs` as two plain
/// generic functions, the same code made a player's update 15% slower
/// (`bench_fixed_walk`, release, interleaved: 11.88 us against 10.33),
/// with fat LTO and one codegen unit -- the optimiser kept `cell_boxes` a
/// call per cell, its region, `near` and `visit` passed through memory.
/// Both forced inline, 10.39: the walk as it was in the game.
#[inline(always)]
pub fn for_each_box<C: Cells, S: BoxSource>(
    cells: &C,
    source: &S,
    min: Corner,
    max: Corner,
    mut visit: impl FnMut(Corner, Corner, bool),
) {
    let (x0, x1) = (min[0].floor() as i32, (max[0] - CONTACT_SKIN).floor() as i32);
    let (y0, y1) = (min[1].floor() as i32, (max[1] - CONTACT_SKIN).floor() as i32);
    let (z0, z1) = (min[2].floor() as i32, (max[2] - CONTACT_SKIN).floor() as i32);
    let (ring_x0, ring_x1) = ((min[0] - S::OVERHANG).floor() as i32, (max[0] - CONTACT_SKIN + S::OVERHANG).floor() as i32);
    let (ring_z0, ring_z1) = ((min[2] - S::OVERHANG).floor() as i32, (max[2] - CONTACT_SKIN + S::OVERHANG).floor() as i32);
    let region = Region { min, max };

    for bz in ring_z0..=ring_z1 {
        for bx in ring_x0..=ring_x1 {
            let ring = !(x0..=x1).contains(&bx) || !(z0..=z1).contains(&bz);
            let Some(column) = cells.column(bx, bz) else {
                // A chunk that has not arrived is nothing to collide
                // with, and it has to stay that way.
                //
                // **This was briefly a wall**, on the argument that
                // falling out of the world at the edge of the loaded
                // area is worse than being stopped by something
                // invisible. It made things very much worse. A player
                // walking normally straddles a chunk seam several times
                // a minute, and the column on the far side of it is
                // *routinely* a frame or two behind -- so the collider
                // was inside a wall constantly, and the escape, whose
                // whole job is to push a body out of a wall, teleported
                // them a metre sideways every time it happened. A rule
                // that fires on the exception has to be right about the
                // exception; this one turned the ordinary case into the
                // exception.
                //
                // Falling through an unarrived chunk is what a loading
                // gate is for: a game does not run its collider until the
                // columns round the body are in.
                continue;
            };
            for by in y0..=y1 {
                let block = column.block(by);
                let near = |dx: i32, dy: i32, dz: i32| cells.block_at(bx + dx, by + dy, bz + dz).unwrap_or(AIR);
                source.cell_boxes(block, [bx, by, bz], ring, &region, near, &mut visit);
            }
        }
    }
}

/// Whether two boxes overlap by more than the contact skin on every axis.
///
/// Touching is not overlapping: a sweep leaves the two flush on purpose, and
/// calling that an overlap would have every landing push the body somewhere.
#[inline]
pub fn overlaps(min: Corner, max: Corner, bmin: Corner, bmax: Corner) -> bool {
    min[0] < bmax[0] - CONTACT_SKIN
        && max[0] > bmin[0] + CONTACT_SKIN
        && min[1] < bmax[1] - CONTACT_SKIN
        && max[1] > bmin[1] + CONTACT_SKIN
        && min[2] < bmax[2] - CONTACT_SKIN
        && max[2] > bmin[2] + CONTACT_SKIN
}

/// Whether the box `min`..`max` is inside any block's box at all.
pub fn overlaps_any<C: Cells, S: BoxSource>(cells: &C, source: &S, min: Corner, max: Corner) -> bool {
    let mut hit = false;
    for_each_box(cells, source, min, max, |bmin, bmax, _| {
        hit = hit || overlaps(min, max, bmin, bmax);
    });
    hit
}

/// Hands every box the collider `min`..`max` is actually *inside* to `visit`
/// -- blocks, and the `others` (other bodies' boxes, which are never stepped
/// onto by this tag).
///
/// [`for_each_box`] answers a coarser question, and deliberately: it walks
/// the cells the collider spans and hands over every box in them, touched or
/// not, because a sweep does its own overlap test per axis and wants the
/// candidates rather than the answers.
///
/// It is the wrong question for "get me out of here": measuring the way out
/// against a box the collider is not touching asks the body to travel a
/// distance that means nothing, and an escape that refuses a side past some
/// distance then leaves by another face and flings the body across the room.
///
/// **For blocks that cannot happen** while the cell range is derived from
/// the collider's own box; the filter costs a comparison and finds nothing.
/// Other bodies are the case that survives: placed by the network rather
/// than by this grid, one can sit squarely inside the cells the collider
/// spans while touching none of it.
pub fn for_each_overlap<C: Cells, S: BoxSource>(
    cells: &C,
    source: &S,
    min: Corner,
    max: Corner,
    others: impl IntoIterator<Item = (Corner, Corner)>,
    mut visit: impl FnMut(Corner, Corner, bool),
) {
    for_each_box(cells, source, min, max, |bmin, bmax, unclimbable| {
        if overlaps(min, max, bmin, bmax) {
            visit(bmin, bmax, unclimbable);
        }
    });
    for (bmin, bmax) in others {
        if overlaps(min, max, bmin, bmax) {
            visit(bmin, bmax, false);
        }
    }
}

/// What a sweep along one axis found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// How far the move may go, in the same sign as it was asked for.
    pub allowed: f32,
    /// Whether anything stopped it short.
    pub blocked: bool,
    /// The highest surface among the things that stopped it -- what a
    /// step up would have to climb. Infinite when something never stepped
    /// onto stopped it.
    pub top: f32,
}

/// How far the box `min`..`max` may travel `delta` along `axis` before
/// something stops it: a block's box, or one of `others` (other bodies, which
/// are stepped over like anything else of their height).
///
/// Only boxes that overlap on the *other* two axes can be hit, and that
/// overlap is strict: a body standing exactly on a floor is not blocked from
/// walking along it, and one flush against a wall is not blocked from
/// sliding down it.
pub fn sweep_axis<C: Cells, S: BoxSource>(
    cells: &C,
    source: &S,
    min: Corner,
    max: Corner,
    delta: f32,
    axis: usize,
    others: impl IntoIterator<Item = (Corner, Corner)>,
) -> Contact {
    let mut lo = min;
    let mut hi = max;
    if delta > 0.0 {
        hi[axis] += delta;
    } else {
        lo[axis] += delta;
    }

    let mut contact = Contact {
        allowed: delta,
        blocked: false,
        top: f32::NEG_INFINITY,
    };
    let mut consider = |bmin: Corner, bmax: Corner, unclimbable: bool| {
        let surface = if unclimbable { f32::INFINITY } else { bmax[1] };
        for other in 0..3 {
            if other == axis {
                continue;
            }
            if min[other] >= bmax[other] - CONTACT_SKIN || max[other] <= bmin[other] + CONTACT_SKIN {
                return;
            }
        }
        // **And the same question on the axis being swept: a box the
        // collider has already gone past cannot stop it going further.**
        //
        // The clamp below turns a negative gap -- "this is behind me" --
        // into zero, and a zero gap is exactly what "touching, stop
        // here" looks like. While every solid filled its cell that could
        // never fire, because the box holding a body up is in the cell
        // *below* their feet and the walk starts at the cell the feet are
        // in. A campfire is a quarter of a cell and a backpack half of
        // one, so the thing you stand on top of is in the very cell your
        // feet occupy -- and every upward sweep was handed it as an
        // obstacle overhead.
        //
        // **That is why jumping off a campfire did nothing.** The jump
        // fired, the velocity was set, the sweep reported blocked with
        // zero travel, and the mover zeroed the velocity again. Not a
        // short hop: no movement at all, every time, on the blocks that
        // are shorter than their cell.
        //
        // Only the side being moved away from is rejected. A box the
        // collider is *inside* still blocks, which is what keeps
        // somebody buried in a wall from walking out through it and
        // leaves that case to the escape, where it belongs.
        let behind = if delta > 0.0 {
            bmax[axis] <= max[axis] + CONTACT_SKIN
        } else {
            bmin[axis] >= min[axis] - CONTACT_SKIN
        };
        if behind {
            return;
        }
        let gap = if delta > 0.0 {
            (bmin[axis] - max[axis] - CONTACT_SKIN).max(0.0)
        } else {
            (bmax[axis] - min[axis] + CONTACT_SKIN).min(0.0)
        };
        // **No slack for a short step.** This used to require the gap
        // to be a contact skin *nearer* than the move before it counted
        // as blocking, which quietly means a move shorter than the skin
        // can never be blocked by anything. A body pressed against a
        // wall and sliding along it asks for exactly such a move on the
        // blocked axis every frame -- and each one takes them a
        // ten-thousandth of a block further in. It is invisible until
        // the total passes the skin, at which point they are *inside*
        // the wall as far as the escape is concerned, and it launches
        // them onto its roof.
        if gap.abs() < contact.allowed.abs() {
            // Nearer than anything found so far: it alone decides both
            // where the move stops and how high a step would have to be.
            contact.allowed = gap;
            contact.blocked = true;
            contact.top = surface;
        } else if contact.blocked && gap.abs() <= contact.allowed.abs() + CONTACT_SKIN {
            // Level with the nearest: a wall of two blocks is stepped
            // over only if the *taller* of them can be.
            contact.top = contact.top.max(surface);
        }
    };

    for_each_box(cells, source, lo, hi, &mut consider);
    for (omin, omax) in others {
        if omin[0] < hi[0] && omax[0] > lo[0] && omin[1] < hi[1] && omax[1] > lo[1] && omin[2] < hi[2] && omax[2] > lo[2] {
            consider(omin, omax, false);
        }
    }
    contact
}

#[cfg(test)]
#[path = "collide_tests.rs"]
mod tests;
