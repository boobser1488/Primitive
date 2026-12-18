//! Lips: the top block at the edge of a rise, lowered a quarter at a time,
//! so a gentle slope is a ramp and not a stair.
//!
//! ## What was asked
//!
//! "Сделай в генерации плавные переходы с помощью новой механики ломания
//! блоков (учти голую землю)." The ground is a height field rounded to whole
//! blocks, so every slope -- however gentle -- was a flight of one-block
//! stairs, and a step of a block is more than a body climbs without a jump
//! (`geometry::PLAYER_STEP_HEIGHT`, half of one). Walking up a down was a
//! hop every few metres; a horse or a boar had the same stair to take.
//!
//! The dig already writes a block that fills a quarter, a half or three
//! quarters of its cell from the floor up (`dig::lowered`), and everything
//! that has to agree about a cell's shape -- the collider, the ground probe,
//! the animals' footing, the mesher, the save -- reads that id already. So
//! the generator lays the same ids: at the top of each rise the columns
//! nearest the edge have their top block lowered, the first by three
//! quarters, the next by a half, the next by one, and walking up the slope
//! is four quarter steps where it was one block.
//!
//! ## How many quarters, and where
//!
//! **From the whole-block heights round the column**, not from the smooth
//! field under them. Along each of the four ways out of a column: how far to
//! the first column one lower (`down`), and how far the other way to the
//! first one higher (`up`). The two together are the width of this terrace
//! of the stair along that line, and a column `down` from the edge of a
//! terrace `width` wide stands `down / width` of the way up it -- which is
//! its lip in quarters. A terrace four wide or more is a ramp over its first
//! three columns, 1/4, 1/2, 3/4, and then the whole block; a terrace two wide
//! is a half and a whole, which is a slope of a half a column; a terrace one
//! wide is a slope of one, and stays the stair it is, which is a hillside
//! and not a walk. The most-lowered answer of the four ways wins, so a
//! column at the corner of a rise is a ramp both ways.
//!
//! **That was the even ramp, and it is no longer every ramp.** A hillside
//! of nothing but 1/4, 1/2, 3/4 was one flight of identical steps repeated
//! to the horizon ("сливаются в кашу"), so the profile of each rise is bent
//! by a slow field and pushed by a hash, held to a stride a column whatever
//! shape it takes -- see [`profile`]. And the riser between two lips wears
//! the turf's cut edge rather than its top (`FaceLayers::turf_edge` in the
//! client), which is the other half of the same report.
//!
//! Rejected: *the fraction of the smooth field* (`terrain_height` before it
//! rounds). It is the right number on open ground and the wrong one exactly
//! where it matters: the lakes, the river cuts and the lake shores are all
//! applied to the *rounded* heights afterwards (`height_on_planet`), so at a
//! bank the fraction describes ground that is not there -- and carrying a
//! second, fractional tile through the tile caches costs memory on every
//! generator thread for a number the neighbours already say. The whole-block
//! heights are what the player walks on; they are what the ramp is fitted
//! to.
//!
//! ## What is lowered and what is not
//!
//! * **Soil, turf, sand and gravel** -- what a hillside is covered in
//!   ([`takes_a_lip`]). Not rock: a slope steep enough to shed its soil is a
//!   face (`surface_for`), and a face is climbed or gone round. Not mud,
//!   clay or peat, which are the water's edge; not permafrost; not snow.
//! * **Not at a cliff.** A column with a drop of more than one block beside
//!   it keeps its edge: a lip there is a ledge over a fall, not a ramp.
//! * **Not at the water.** A column under the waterline, or beside one that
//!   is, keeps its bank whole: a bite is a hole to the water (`logic::water`
//!   washes cut earth away), and a shore of lips would be a shore that
//!   dissolves the first time water moves.
//! * **Not at a hole.** See the next part but one.
//! * **Under what stands on the ground, as what stands there allows** --
//!   see the next part.
//!
//! **So a lip is the one thing this changes about the ground**, and a test
//! says so: a landforms chunk with every lip made whole again, and every
//! feature it had to meet put back on the whole block it was laid on, is to
//! the block the chunk from before lips existed.
//!
//! ## Why there is still a lip on very nearly every slope
//!
//! A player looked at this ground and called it layers: "слои ландшафта
//! странные и слишком гладкие". The lips were half of what they were looking
//! at. A shelf twenty columns wide -- which is what the landforms' country
//! was, measured (`landforms::GRAIN_HEIGHT`) -- gets a rim of 1/4, 1/2, 3/4
//! round its edge and stays flat in the middle, and a hillside of those from
//! a distance is a contour map with the lines drawn in.
//!
//! *Rejected: fewer lips* -- a lip on some slopes and not others, by a hash
//! or a field. It reads as damage rather than as ground, and it costs
//! exactly what the lips were made to buy: a column left whole at the edge
//! of a terrace is a block-high step, and a block is more than a body climbs
//! (`geometry::PLAYER_STEP_HEIGHT`). The ramp is not the fault. The fault
//! was that a shelf twenty wide has no ramp in it to speak of -- three
//! columns of quarters and seventeen of plain -- and the answer is to stop
//! drawing shelves twenty wide. The grain does that: the landforms' bands
//! are now three to seven columns, which is the width a lip *is* a ramp, and
//! the rim and the slope became the same thing.
//!
//! What the grain does change here is that a lip is no longer laid on every
//! rise. A grain crest on hard rock is a drop of more than a block, and a
//! column beside one of those keeps its edge by the rule above: the
//! landforms now have small faces in open country, which is where the
//! outcrops and the scree at their feet come from.
//!
//! ## What stands on a lip
//!
//! This runs after everything that stands or lies on the ground, and it used
//! to lower only a column with air over it or a plant that roots in the lip.
//! Everything else -- a trunk, a bush, a boulder, a pebble, a stick -- kept
//! the whole block it was put on, and a hillside showed it: "деревья растут
//! только на полных блоках, камни также только так появляются". Every tree
//! and every stone on a slope stood on a step of its own with the ramp going
//! past it, and the smooth parts were bare. What the slope says now comes
//! first, and each kind of thing meets the lip the way it can:
//!
//! * **What is drawn at the real top stays on the lip** -- a tuft, a flower,
//!   a berry bush, a pebble, a flint, a stick, ash, fallen leaves: anything
//!   that grows or lies (`types::is_cross`, `types::is_flat`) and that
//!   `types::can_grow_on` lets have the lip for ground. The mesher, the aim
//!   and the cracks put it on the lip's real top (`types::stand_drop`), and
//!   none of them is collided with.
//! * **A standing trunk goes down into the lip's cell: a root flare.** The
//!   cell the lip would have been is the trunk's own log, upright, standing
//!   on the whole block under it; the lips round it form as the slope says,
//!   so the bark shows a quarter to three quarters further down on the low
//!   side, which is how a trunk meets a hillside. A trunk of pieces
//!   (`branches`) gets the log of its bark (`types::piece_log`), which is a
//!   foot wider than the piece over it: what it costs is two sixteenths of
//!   bark round the foot, and it reads as the flare. Felling is unchanged in
//!   kind -- the flare is the stump, standing on the ground, and cutting it
//!   drops what stands on it as cutting the foot of any trunk does
//!   (`logic::felling`). Weighed and rejected:
//!   - *the whole block kept under the trunk*, which is what there was: a
//!     turf plinth with its grass sides showing under every tree on a slope,
//!     the pattern the player saw;
//!   - *the trunk's lowest piece cut short to meet the lip*: a log or a piece
//!     shorter than its cell is a new shape for the collider, the mesher, the
//!     light, the felling, the support rules and the save -- all of it for the
//!     bottom quarter of a tree that nobody walks under;
//!   - *the piece itself carried down* instead of the log: twelve sixteenths
//!     of trunk in a cell that was ground leaves a slot two sixteenths wide
//!     and a block deep round every tree.
//! * **A boulder is bedded**: the lip's cell is the boulder's own stone, and
//!   the stone over it stays -- a rock half sunk in a hillside, standing a
//!   block and a bit out of the low side. A stone with more stone on it is
//!   not a boulder but a course of a wall, and it keeps its whole block.
//!   Rejected: *the stone moved down a
//!   cell*, which leaves its top flush with the terrace above -- a paving
//!   stone, not a boulder -- and *a stone drawn lowered*, which would be a
//!   cube that is not in its cell for the collider, the light and every face
//!   that is culled against it.
//! * **A bush is rooted in the slope the same way**: its bottom leaf fills
//!   the lip's cell. Leaves are pushed through, not walked on
//!   (`types::is_collidable`), so what this costs is a hollow under the bush
//!   a quarter to three quarters deep, and a body inside a bush on a slope
//!   is a body in a bush. Rejected: *the lip under the leaf*, which is a
//!   bush floating over its own gap, and *the whole block kept*, the plinth.
//! * **A hollow log settles into the slope**: the lip's cell is the log
//!   itself, lying on the whole block under it, and the cell it was laid in
//!   is air. It used to keep its whole block like any log on the ground --
//!   and the generator kills the turf under deadfall, so what a hillside
//!   showed was a hollow log on a dirt plinth with the ramp going past it:
//!   "полые брёвна под собой создают блок земли и не лежат на плавных
//!   переходах". Settled, it is flush with the terrace above and stands out
//!   of the low side, which is how a log lies across a bank. A hollow run is
//!   one tube, so the generator lays a run either all on lip columns or all
//!   on whole ones ([`WorldGen::lipped`]) and the whole run settles or none
//!   of it does. Rejected: *the log drawn lowered onto the lip*, the cube
//!   out of its cell the boulder's paragraph turns down.
//! * **Anything else keeps the whole block it was put on**: a wall's
//!   footing, a mound, a sapling's stem (a twig, too thin to flare), a bough
//!   or a log lying on the ground, a canopy low enough to touch it. Each of
//!   those either needs a full floor or is something somebody built, and a
//!   plinth under a rarity is not the pattern of a whole hillside.
//!
//! A column whose ground something else already replaced -- a ruin's floor,
//! the dirt under a fallen giant -- is left alone whatever stands on it (see
//! `lay_lips`).
//!
//! ## Not at a hole
//!
//! "Эти тонкие блинчики возле пещер и ям тоже убери." The ramp is read off
//! the height field, and the cave carver takes cells out of the ground
//! without telling the height field it has: so a lip was cut over a cave
//! that had eaten the cell under it -- a quarter of turf over the dark, a
//! plate with nothing holding it up -- and beside a column whose top the
//! carver had taken, where the height field still said the ground went on
//! level and the ramp ran on down to the brink of the hole in plates. A
//! little flight of pancakes into every mouth. Measured over the downs, the
//! origin and the globe's first country (`probe_the_pancakes_at_the_holes`):
//! lips over air 20, 33 and 32, lips at the brink of a hole 29, 72 and 53,
//! and none of either after (`no_lip_hangs_over_a_cave_or_steps_down_into_one`);
//! one to two lips in a hundred are a whole block now.
//!
//! So a column is not a lip where the carver took its own top or the cell
//! under it, nor where it took the top of any of its four neighbours: the
//! column keeps its whole block, which at a hole is a ledge and not a plate.
//! The carver is a function of position (`WorldGen::is_cave`) and the
//! heights are the column cache's, so both chunks of a seam give a column
//! the same answer. Rejected: *the lip cut and then propped* -- the cell
//! under it filled back in -- which is a generator undoing its own cave to
//! keep a quarter of turf; and *reading the blocks the carver left*, which
//! the chunk has for its own columns and not for its neighbour's across a
//! seam.
//!
//! ## "Учти голую землю"
//!
//! A lowered turf stays turf (`dig::is_turf_lip`): grass on top, the turf's
//! side cropped to the lip down its faces, and every rule that reads grass --
//! the spread, the plants, the grazing -- reads it as grass. A lip laid as
//! earth would have drawn every rise of every meadow as a brown stripe, a
//! hillside that somebody had been digging at. See `dig::is_turf_lip` for
//! what was weighed.
//!
//! ## Old worlds
//!
//! Only `Scale::Landforms` lays lips, and it is a scale no released version
//! has made a world with. A world of an older scale regenerates its new
//! chunks to the block (`an_old_worlds_new_chunks_are_the_old_generators_
//! to_the_block`), and the landforms' own golden prints hold with every lip
//! made whole and every feature kept on its step (`the_landforms_draw_the_
//! ground_they_drew_before_they_were_made_cheaper`).

use super::{Column, ColumnCache, WorldGen, FEATURE_MARGIN};
use crate::dig::{self, SLICES};
use crate::ground::{self, Form};
use crate::types::{
    block_axis, block_kind, can_grow_on, is_bough, is_branch, is_cross, is_flat, piece_log, Axis, BlockId, Chunk, BLOCK_AIR,
    BLOCK_BUSH_LEAVES, BLOCK_DIRT, BLOCK_DRY_TURF, BLOCK_GRASS, BLOCK_PERMAFROST, BLOCK_SANDY_SOIL, CHUNK_SIZE_X,
    CHUNK_SIZE_Z,
};

/// How far along each way a column looks for the edge of its terrace.
///
/// A wide terrace can spend two columns at one height. Stopping after
/// three columns put every transition in a narrow strip at its very edge.
// Leave the outermost cached column for the neighbour's own ramp: otherwise
// a rise crossing a chunk boundary would flatten on just one side.
pub(super) const REACH: i32 = SLICES as i32 + 1;

// The lookups reach past the chunk into the column cache's margin -- the
// ring one outside the chunk, and `REACH` past that -- and the cache clamps what falls outside it -- which would be a lip decided by the
// wrong ground at every chunk border rather than a panic.
const _: () = assert!(REACH < FEATURE_MARGIN);

const WAYS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

#[cfg(test)]
thread_local! {
    /// Lips off on this thread, for `what_the_landforms_cost_a_chunk` to
    /// time the generator with and without them in one binary.
    pub(super) static LIPS_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Everything that stands on a column keeping the whole block under it,
    /// as before the lips met the features (the module note, "What stands on
    /// a lip"): the before of a before-and-after in one binary, for the
    /// timing and for the prints that hold the rest of the ground still.
    pub(super) static FEATURES_KEEP_THEIR_STEP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Every ramp the even 1/4, 1/2, 3/4 it was before the profiles varied
    /// (`profile`): the before of `probe_the_rhythm_of_a_slope`.
    pub(super) static EVEN_LIPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Lips cut over a cave and at the brink of one, as before they minded
    /// the carver (the module note, "Not at a hole"): the before of
    /// `probe_the_pancakes_at_the_holes`.
    pub(super) static LIPS_OVER_HOLES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What the top cell of a column becomes where the slope wants `lip` in it,
/// with `above` standing on it and `over_that` on that -- or `None` for the
/// whole block it was. See the module note, "What stands on a lip", for each
/// answer and what was weighed against it.
pub(super) fn under(lip: BlockId, above: BlockId, over_that: BlockId) -> Option<BlockId> {
    if above == BLOCK_AIR {
        return Some(lip);
    }
    #[cfg(test)]
    if FEATURES_KEEP_THEIR_STEP.with(std::cell::Cell::get) {
        return (is_cross(above) && can_grow_on(above, lip)).then_some(lip);
    }
    if (is_cross(above) || is_flat(above)) && can_grow_on(above, lip) {
        return Some(lip);
    }
    // A standing trunk of logs: its own log, upright, a cell further down.
    if crate::wood::is_log(above) && block_axis(above) == Axis::Y {
        return Some(above);
    }
    // A trunk of pieces: a bough with wood standing on it, which a limb
    // lying on the forest floor has not.
    if is_bough(above) && is_branch(over_that) {
        return piece_log(above);
    }
    // A boulder, bedded: a whole stone or its cobble, moss and all, with
    // nothing standing on it -- a boulder is one stone of a cluster, and a
    // course under more of itself is a wall's footing
    // (`a_ruin_is_whole_across_a_chunk_seam`).
    if matches!(ground::rock_of(above), Some((_, None | Some(Form::Cobble)))) && over_that == BLOCK_AIR {
        return Some(above);
    }
    (block_kind(above) == BLOCK_BUSH_LEAVES).then_some(above)
}

/// Is this what a lip is cut into? Soil, turf, sand and gravel, whole. See
/// the module note for what is left out and why.
pub(super) fn takes_a_lip(ground: BlockId) -> bool {
    let kind = block_kind(ground);
    // Whole, and nothing in its variant: a generated block that carries a
    // variant (a mossy stone) is not one of these anyway, and one already
    // bitten is not a whole block to lower.
    if ground != kind {
        return false;
    }
    if matches!(kind, BLOCK_GRASS | BLOCK_DIRT | BLOCK_SANDY_SOIL | BLOCK_DRY_TURF) {
        return true;
    }
    if ground::is_soil(kind) {
        return kind != BLOCK_PERMAFROST;
    }
    matches!(ground::rock_of(kind), Some((_, Some(Form::Sand | Form::Gravel))))
}

/// How many quarters a body climbs in one column without a jump: half a
/// block, `geometry::PLAYER_STEP_HEIGHT`, in the lips' own unit. Every
/// profile below is held to it, which is what lets the profile vary at all.
const STRIDE: i32 = (crate::geometry::PLAYER_STEP_HEIGHT * SLICES as f32) as i32;
const _: () = assert!(STRIDE == 2);

/// How far a ramp's profile bends from even, as a power: `2^±BEND` over the
/// even `k / w`, so a shoulder at one end of the range (the climb taken at
/// the brink, 2, 3, 3) and a toe at the other (the climb taken late, 1, 1,
/// 2). See [`profile`].
const BEND: f64 = 1.0;

/// How far one column's lip is pushed off its terrace's profile before it
/// is rounded, in quarters either way: under a half, so a column moves at
/// most one quarter and only where the profile was near a half already.
const JITTER: f64 = 0.6;

/// How fast the bend field turns over, per block: about fifteen blocks from
/// one kind of rise to the other, so a contour line keeps one kind of rise
/// for a few metres and then changes it -- the length a person reads as
/// "this bank" rather than as noise.
const BEND_FREQUENCY: f64 = 0.065;

/// **The quarters of the `k`-th column of a terrace `w` wide**, counted from
/// its lower edge, for a ramp bent by `bend` and a column pushed by
/// `jitter`.
///
/// ## Why the ramp is not always 1/4, 1/2, 3/4
///
/// "Плавные переходы на траве выглядят как ступеньки какие-то однотипные и
/// сливаются в кашу." It was exactly that. The even ramp `k / w` gives every
/// terrace four or wider the same three lips, so every rise of a hillside
/// was the same flight -- measured on the downs of seed 1337
/// (`probe_the_rhythm_of_a_slope`): **80 per cent** of the risers a quarter
/// tall, **78 per cent** of treads one column deep, and more than half of
/// all risers standing in a run of three or more identical steps. A hillside
/// of those is a corrugated sheet: from the middle distance it is stripes at
/// one spacing, from far off one flat tone.
///
/// Now each column reads a slow field for how its rise is shaped -- a
/// shoulder that takes the climb at the brink and lies back, or a toe that
/// lies flat and climbs late, or anything between -- and a hash that pushes
/// it a little off even that. What does *not* vary is the one thing a lip is
/// for: every column is held to `STRIDE` over the column below it and under
/// it, so a body still walks the ramp whatever shape it came out.
///
/// The bounds are the walk, stated both ways: the lip of the `k`-th column
/// is at most `STRIDE * k` over the terrace below (it climbed no faster than
/// a stride a column to get here) and at least `4 - STRIDE * (w - k)` (it
/// can still reach the whole block at `w` a stride a column). Any two lips
/// inside those bounds are within a stride of each other at neighbouring
/// `k`, whichever columns they came from -- which is why the field and the
/// hash may disagree from column to column along the contour as well.
///
/// Rejected: *a pattern per terrace*, chosen once at its edge. A terrace is
/// not a thing the generator has -- it is whatever run of one height a line
/// through a column happens to cross -- and the four ways out of a column
/// cross four of them. A field and a hash are functions of the column, which
/// is what a chunk made without its neighbours can agree on.
pub(super) fn profile(k: i32, w: i32, bend: f64, jitter: f64) -> i32 {
    let whole = SLICES as i32;
    let even = f64::from(k) / f64::from(w);
    let target = f64::from(whole) * even.powf(bend) + jitter;
    let low = (whole - STRIDE * (w - k)).max(1);
    let high = (STRIDE * k).min(whole - 1);
    (target.round() as i32).clamp(low, high)
}

impl WorldGen {
    /// How this column's rise is bent, and how far it is pushed off it. See
    /// [`profile`]. Both nought in a test that asks for the even ramp.
    fn lip_shape(&self, gx: i32, gz: i32) -> (f64, f64) {
        #[cfg(test)]
        if EVEN_LIPS.with(std::cell::Cell::get) {
            return (1.0, 0.0);
        }
        let field = self.fbm(&self.grain_noise, f64::from(gx) + 911.0, f64::from(gz) - 4_127.0, BEND_FREQUENCY, 2);
        let bend = (BEND * (field * 3.0).clamp(-1.0, 1.0)).exp2();
        let roll = super::hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x11B5)) & 0xFFFF;
        let jitter = (f64::from(roll) / 65_535.0 * 2.0 - 1.0) * JITTER;
        (bend, jitter)
    }
}

/// How many quarters of its top block a column keeps, or `None` for the
/// whole block. See the module note for the arithmetic.
fn lip_quarters(columns: &ColumnCache, lx: i32, lz: i32, here: Column, (bend, jitter): (f64, f64), modern: bool) -> Option<u8> {
    let reach = if modern { REACH } else { SLICES as i32 - 1 };
    // EVEN_LIPS reproduces the old three-tread staircase for comparison.
    // A wider even ramp repeats heights and no longer measures that baseline.
    #[cfg(test)]
    let reach = if EVEN_LIPS.with(std::cell::Cell::get) { SLICES as i32 - 1 } else { reach };
    let height = here.height;
    // Under the water or at it: a bank, not a slope.
    if height <= here.water {
        return None;
    }
    let mut quarters = SLICES as i32;
    for (dx, dz) in WAYS {
        let beside = columns.at(lx + dx, lz + dz);
        // Beside standing water: the bank keeps its edge.
        if beside.height < beside.water {
            return None;
        }
        let mut down = None;
        for k in 1..=reach {
            let there = columns.at(lx + dx * k, lz + dz * k).height;
            if there > height {
                break;
            }
            if there < height {
                if there < height - 1 {
                    // A drop of more than a block: a cliff's edge right
                    // here keeps the column whole; further off it is not
                    // this terrace's edge.
                    if k == 1 {
                        return None;
                    }
                } else {
                    down = Some(k);
                }
                break;
            }
        }
        let Some(down) = down else {
            continue;
        };
        // The other way, to the rise this terrace stands under. Not found
        // within reach is a terrace at least as wide as a whole ramp.
        let mut up = reach + 1;
        for k in 1..=reach {
            let there = columns.at(lx - dx * k, lz - dz * k).height;
            if there > height {
                up = k;
                break;
            }
            if there < height {
                break;
            }
        }
        let width = (down + up - 1).min(reach + 1);
        if down >= width {
            // The whole block the ramp climbs to.
            continue;
        }
        // About `down / width` of the way up the terrace, bent and pushed
        // (`profile`), and never less than one: a lip of nothing is a hole.
        quarters = quarters.min(profile(down, width, bend, jitter));
    }
    (quarters < SLICES as i32).then_some(quarters as u8)
}

impl WorldGen {
    /// Whether this column will be cut into a lip -- its own answer, before
    /// the foot of a rise is minded. Asked by the deadfall, so a hollow run
    /// lies on lips or on whole blocks and never across both (the module
    /// note, a hollow log). Nothing is a lip on a scale that lays none.
    pub(super) fn lipped(&self, columns: &ColumnCache, (origin_x, origin_z): (i32, i32), lx: i32, lz: i32) -> bool {
        if !self.scale.landformed() {
            return false;
        }
        #[cfg(test)]
        if LIPS_OFF.with(std::cell::Cell::get) || FEATURES_KEEP_THEIR_STEP.with(std::cell::Cell::get) {
            return false;
        }
        self.own_lip(columns, (origin_x, origin_z), lx, lz).is_some()
    }

    /// A column's own lip, from the slope and from the holes round it: what
    /// [`lip_quarters`] says, unless the cave carver has been at the column
    /// or beside it. See the module note, "Not at a hole".
    fn own_lip(&self, columns: &ColumnCache, (origin_x, origin_z): (i32, i32), lx: i32, lz: i32) -> Option<u8> {
        let (gx, gz) = (origin_x + lx, origin_z + lz);
        let here = columns.at(lx, lz);
        let modern = self.edition >= super::Edition::Globe;
        let quarters = lip_quarters(columns, lx, lz, here, self.lip_shape(gx, gz), modern)?;
        if !modern { return Some(quarters); }
        #[cfg(test)]
        if LIPS_OVER_HOLES.with(std::cell::Cell::get) {
            return Some(quarters);
        }
        // Asked only of a column the slope has already made a lip of -- one
        // in a few -- so the samples of the carver are paid where they
        // can change something.
        let holed = self.is_cave(gx, here.height, gz)
            || self.is_cave(gx, here.height - 1, gz)
            || WAYS.iter().any(|&(dx, dz)| {
                // The cell beside the lip's own: a lower neighbour's top, or
                // a higher one's cell at this height. A hole in the bank
                // *over* that cell leaves the lip a wall to stand against,
                // and kept whole there it was a block-high step on a slope
                // with no hole on it to speak of.
                let beside = columns.at(lx + dx, lz + dz);
                beside.height >= beside.water && self.is_cave(gx + dx, beside.height.min(here.height), gz + dz)
            });
        (!holed).then_some(quarters)
    }

    /// Lowers the top block at the edge of every gentle rise in the chunk.
    /// See the module note.
    pub(super) fn lay_lips(&self, blocks: &mut [BlockId], columns: &ColumnCache, origin_x: i32, origin_z: i32) {
        if !self.scale.landformed() {
            return;
        }
        #[cfg(test)]
        if LIPS_OFF.with(std::cell::Cell::get) {
            return;
        }
        // Every column's own answer, for the chunk and the ring round it,
        // which the foot of a rise is asked about below.
        const SPAN: i32 = CHUNK_SIZE_X as i32 + 2;
        let mut own = [SLICES; (SPAN * SPAN) as usize];
        for z in -1..=CHUNK_SIZE_Z as i32 {
            for x in -1..=CHUNK_SIZE_X as i32 {
                if let Some(quarters) = self.own_lip(columns, (origin_x, origin_z), x, z) {
                    own[((z + 1) * SPAN + x + 1) as usize] = quarters;
                }
            }
        }
        let own_at = |x: i32, z: i32| own[((z + 1) * SPAN + x + 1) as usize];
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let mut quarters = own_at(lx, lz);
                if quarters >= SLICES {
                    continue;
                }
                let height = columns.at(lx, lz).height;
                if height < 0 || height + 1 >= self.top() {
                    continue;
                }
                // **A hollow log settles into the lip's cell**, on the column's
                // own answer and not the foot's: the deadfall laid the run on
                // that answer (`lipped`), so every cell of it settles together.
                if self.settle_hollow_log(blocks, columns, (origin_x, origin_z), lx, lz, height) {
                    continue;
                }
                // **The foot of a rise keeps what the rise needs of it.** A
                // column can be a lip for one way and stand at the foot of
                // a rise the other -- a corner -- and lowered there it
                // turned the rise's quarter step back into a block, or more
                // than one: measured on the downs, one rise in twenty that
                // the ramp had made walkable. The climb from here onto a
                // neighbour one higher is `1 + theirs - ours` in quarters of
                // a block, and it has to stay within a half: a rise of one
                // quarter leaves this column three at least, and anything
                // taller leaves it whole.
                for (dx, dz) in WAYS {
                    if columns.at(lx + dx, lz + dz).height == height + 1 {
                        let theirs = own_at(lx + dx, lz + dz);
                        quarters = quarters.max((theirs + 2).min(SLICES));
                    }
                }
                if quarters >= SLICES {
                    continue;
                }
                let ground_index = Chunk::index(lx as usize, height as usize, lz as usize);
                let above_index = Chunk::index(lx as usize, height as usize + 1, lz as usize);
                let ground = blocks[ground_index];
                // **The column's own ground and nothing laid over it.** A
                // longhouse's earth floor, the bare dirt under a fallen giant
                // -- a pass before this one wrote them, and lowered they were
                // a floor with a step in it and a find that did not match
                // across a chunk seam (`a_ruin_is_whole_across_a_chunk_seam`).
                // What the column was filled with is the ground; anything
                // else in that cell is somebody's.
                let here = columns.at(lx, lz);
                if ground != here.surface.top || !takes_a_lip(ground) {
                    continue;
                }
                // What stands on it decides what the cell becomes: the lip,
                // or the foot of the thing itself. See the module note.
                let over_that = if height + 2 < self.top() {
                    blocks[Chunk::index(lx as usize, height as usize + 2, lz as usize)]
                } else {
                    BLOCK_AIR
                };
                let lip = dig::lowered(ground, quarters);
                let Some(cell) = under(lip, blocks[above_index], over_that) else {
                    continue;
                };
                // **A ruin's ground is the ruin's.** A stone fallen off a
                // wall lies on the ground exactly as a boulder does, and
                // bedded into the lip it ate the turf the site laid -- the
                // generator disagreeing with its own plan, which
                // `a_ruin_is_whole_across_a_chunk_seam` reads cell by cell.
                // A lip is still cut there: the ruin's own test reads its
                // ground through `dig::whole`.
                if cell != lip && self.ruin_claims(origin_x + lx, origin_z + lz) {
                    continue;
                }
                blocks[ground_index] = cell;
            }
        }
    }

    /// A hollow log lying on this column's ground, moved down into it. True
    /// if it was. See the module note, a hollow log.
    ///
    /// The ground is the column's own, or the dirt the deadfall left of its
    /// turf (`place_deadfall`, the dead turf under a trunk) -- which is
    /// exactly why the log used to stand on a plinth: dirt where the surface
    /// said grass is "somebody's", and the lip passed it by.
    fn settle_hollow_log(
        &self,
        blocks: &mut [BlockId],
        columns: &ColumnCache,
        origin: (i32, i32),
        lx: i32,
        lz: i32,
        height: i32,
    ) -> bool {
        let ground_index = Chunk::index(lx as usize, height as usize, lz as usize);
        let above_index = Chunk::index(lx as usize, height as usize + 1, lz as usize);
        let log = blocks[above_index];
        if !crate::hollow::is_hollow_log(log) || !self.lipped(columns, origin, lx, lz) {
            return false;
        }
        let top = columns.at(lx, lz).surface.top;
        let ground = blocks[ground_index];
        let dead_turf = ground == BLOCK_DIRT && block_kind(top) == BLOCK_GRASS;
        if !takes_a_lip(top) || (ground != top && !dead_turf) {
            return false;
        }
        blocks[ground_index] = log;
        blocks[above_index] = BLOCK_AIR;
        true
    }
}
