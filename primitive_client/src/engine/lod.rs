//! Distant chunks, meshed out of bigger blocks.
//!
//! ## Why this exists, and what it is not
//!
//! The solid pass is bound by **triangle count**, not by pixels. The
//! measurement that decided this feature: at 1280x720 the pass sends
//! 1.35 million triangles behind 0.9 million pixels, and putting *ten
//! times* the pixels in front of it costs 19% more. The average terrain
//! triangle is smaller than a pixel and is billed at the fixed 2x2
//! fragment quad the rasteriser works in, so the only lever that moves
//! the number is fewer and larger triangles at range.
//!
//! This is therefore not a fidelity setting with a speed side effect. It
//! is the one remaining lever on the pass that costs the most.
//!
//! ## The mechanism, in one sentence
//!
//! A distant chunk's *neighbourhood* -- the padded block-and-light box
//! the mesher reads -- is rewritten so that every 2x2 column of cells
//! holds one material and one light level, and then the **ordinary
//! mesher runs on it unchanged**.
//!
//! **That is the whole design, and the reason for it is risk.** The
//! alternative was a second mesher that emits big quads directly, and it
//! would have had to re-earn everything `mesh.rs` already gets right:
//! winding (`FrontFace::Ccw`, and a box wound inside out draws its far
//! side through its near one), the face index that carries the lighting
//! normal, the five-bit tiling UV, the greedy merge, the T-junction
//! closing, the direction groups `renderer::solid_ranges_facing` culls
//! by. Coarsening the *input* instead means none of those can be got
//! wrong here: whatever comes out is a correct mesh of a blockier world.
//!
//! The reduction then comes from the greedy merge (see
//! `mesh::MERGE_COPLANAR_FACES`) having far less to disagree about: four
//! neighbouring columns that used to differ by a block of height, a
//! material or a light level now hold exactly the same thing, so one
//! rectangle covers what four used to.
//!
//! **Coarsening the blocks is only half of it**, and finding that out
//! was the whole of this feature's difficulty. The merge joins two faces
//! only when all four of their corners agree about light *and* ambient
//! occlusion, and occlusion is worked out per cell from the eight cells
//! around it. On natural ground almost every top face has a step
//! somewhere on its edge, so a chunk of meadow merges 256 top faces into
//! about 240 quads however simple its blocks are -- measured, at 7% off
//! the solid pass for the coarsening alone. The other half is that a
//! coarse chunk is **lit flat**: see `Neighbourhood::mark_coarse` and
//! `flat_lit` in `build_mesh`. With both, the same band gives up nearly
//! half its triangles.
//!
//! ## Seams: why there is no hole, ever
//!
//! Two rules, and between them they make the boundary a non-event.
//!
//! 1. **A coarse cell is opaque if *any* of its cells was.** So the
//!    volume a coarse chunk draws is a *superset* of the real solid
//!    volume it stands for. Never a subset -- that is the direction that
//!    opens holes, and it is the reason this is not "take the majority",
//!    which looks better on a slope and lets you see through the world
//!    at the boundary.
//!
//! 2. **Only the chunk's own cells are coarsened; the one-block ring of
//!    padding around them stays real.** A face at the seam is therefore
//!    culled exactly when the *real* neighbouring block is opaque -- and
//!    a real opaque block is inside its own chunk's coarse cell by rule
//!    1, whatever level that chunk is meshed at. So the far side is
//!    always drawing something there.
//!
//! Put together: chunk A hides a face only where chunk B has solid
//! matter, and chunk B's solid matter is never less than the world's. A
//! chunk's mesh depends on nothing but its own level, so **changing one
//! chunk's level never dirties its neighbours** and there is no cascade
//! to schedule.
//!
//! What the player does see at the boundary is the ground being up to a
//! block fatter on the far side of it -- a low terrace, not a gap. That
//! is the price of rule 1, and it is the right one to pay: at ten chunks
//! a block is four pixels.
//!
//! ## Why the vertical axis is left alone
//!
//! The obvious form of this is 2x2x2, and it is not what runs. Two
//! reasons, in order of weight:
//!
//! * **A step in height is what a player sees.** Coarsening x and z
//!   makes a distant hillside blockier from above; coarsening y moves
//!   the *skyline*, and a whole ring of the world rising a block as you
//!   walk toward it is exactly the artefact this feature has to not
//!   have. Horizontally, flat ground -- which is most of a plains world
//!   -- comes out at precisely the height it really is.
//! * The neighbourhood is only filled up to the chunk's own skyline plus
//!   one plane (`Neighbourhood::fill`), so a cell that grew upward out
//!   of that band would be meshed against whatever the previous chunk to
//!   use the pooled buffer left there.
//!
//! The vertical factor is still in the table, and `coarsen` honours it,
//! because "we tried it and it costs more than it buys" is worth being
//! able to re-measure rather than re-derive -- and it does cost more:
//! 2x2x2 came out at 268k solid triangles where 2x1x2 came out at 236k,
//! for the reason under `CELL`.

use primitive_shared::types::{
    block_kind, is_branch, is_cross, is_cutout, is_flat, is_liquid, is_opaque, BlockId, BLOCK_AIR,
    BLOCK_BIRCH_LOG, BLOCK_LOG, BLOCK_STRIPPED_LOG, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
};

use primitive_shared::worldgen::SEA_LEVEL;

use crate::engine::mesh::Neighbourhood;

/// The coarsest level there is. Two bands.
pub const MAX_LEVEL: u8 = 2;

/// Blocks per coarse cell at each level: (horizontal, vertical).
///
/// **Both coarse bands are 2x2, and that is a measurement rather than an
/// oversight.** Over 361 chunks of the world `far` around the shore the
/// benchmark stands on (see `what_a_coarse_chunk_costs`), solid
/// triangles came out:
///
/// ```text
/// full detail   449_621
/// 2x2           235_860     -48%
/// 4x4           278_724     -38%   <- worse than 2x2
/// 2x2x2         268_364     -40%   <- worse than 2x2
/// ```
///
/// **4x4 goes backwards, and the reason is relief.** A coarse column
/// stands as tall as the *tallest* of the columns it swallows (it has
/// to; see the module note on why nothing may get shorter), and the
/// maximum of sixteen samples overshoots much further than the maximum
/// of four. So the ground gains height variation rather than losing it:
/// the tops do get cheaper, and the walls between the plateaus more than
/// spend it -- +X, -X, +Z and -Z each grew by a fifth going from 2x2 to
/// 4x4. It also fattens every thin upright thing of rock -- a spire --
/// into a four-block block, which is an artefact a player can point at.
/// Trunks are not fattened at any cell size: they are carried through
/// whole, because a fattened trunk was the one a player *did* point at
/// (see `carried_whole`).
///
/// Coarsening y loses for the same reason and a second one; see the
/// module note.
///
/// So the far band is not coarser geometry. What it is instead is the
/// band where the grass stops being meshed at all -- see
/// `keeps_sprites`, which is where its saving comes from.
const CELL: [(usize, usize); MAX_LEVEL as usize + 1] = [(1, 1), (2, 1), (2, 1)];

/// How far a chunk has to travel past a threshold before its level
/// changes, in chunks.
///
/// **Without this a chunk sitting on the line rebuilds every time the
/// player steps across a block boundary**, because the distance is a
/// float and the threshold is a number it wanders either side of. That
/// is a remesh, an arena upload and a visible pop, several times a
/// second, for a chunk at the edge of sight. A whole chunk of margin
/// means crossing it takes sixteen blocks of walking in one direction.
const HYSTERESIS: f32 = 1.0;

/// How far from the player, in chunks, a stone lying on the ground keeps its
/// thickness (`engine::relief`); further out it is the flat quad again.
///
/// **Why there has to be a line at all.** A stone with a thickness is forty
/// quads where the flat one was one, and there are a great many of them: 27
/// a chunk on the plains, 41 in an oak wood, 48 in a birch wood or a taiga
/// (`relief::cost::what_stones_cost_the_mesher`). Given to every chunk of
/// the benchmark world at render distance 24, the world went from 6.17 to
/// 8.83 million triangles and the arena from 290 to 422 MB; kept out of the
/// coarse bands only, 6.99 million and 331 MB; inside this line, 6.33
/// million and 298 MB, of which the chunks within three of the player hold
/// 83 thousand triangles more than they did flat. All that -- for thickness
/// nobody can see: a stone's rim is a texel of a picture laid 0.74 of a
/// block wide, 0.046 of a block, which at 1920x1080 and a field of view of
/// ninety is a pixel at twenty-five blocks and half of one at fifty.
///
/// **Why at the mesher and not the draw.** Keeping the sides in a range of
/// their own and not drawing it past the line would have saved the GPU the
/// triangles and kept every megabyte, and memory was the larger half of the
/// bill. The price of deciding it here is one more ring of chunks rebuilt
/// as the player walks -- the chunks crossing *this* line, which is a ring a
/// quarter the circumference of the first coarse band's -- rebuilt by the
/// same machinery, `restripe_detail_levels`, that the bands already use.
///
/// **Four**, with `HYSTERESIS` either side: a chunk gains its stones'
/// thickness once it is within three chunks -- nearest block about forty
/// blocks off, where the rim is under a pixel and a half at 1080p -- and
/// gives it up past five. Nearer than that the change would be visible as
/// the stones in front of a walking player popping up out of the ground.
///
/// **The default of a setting now** (`ClientSettings::relief_chunks`), not
/// the line itself: a weak machine gives the thickness up nearer or
/// altogether, and zero is exactly the flat quads the game drew before
/// stones had any.
pub const RELIEF_CHUNKS: i32 = 4;

/// Whether a chunk `distance_chunks` away is inside a line `line_chunks`
/// out, given whether it was built as inside. A Schmitt trigger for
/// `level_at`'s reason (see `HYSTERESIS`), and a line at zero or below is
/// no line: nothing is inside it.
///
/// One function for the two lines that are the player's to move -- the
/// stones' thickness and the see-through canopy -- so the two cannot come
/// to disagree about what "a chunk past the line" means.
fn inside_line(distance_chunks: f32, line_chunks: i32, current: bool) -> bool {
    if line_chunks <= 0 {
        return false;
    }
    let line = line_chunks as f32;
    if current {
        distance_chunks < line + HYSTERESIS
    } else {
        distance_chunks < line - HYSTERESIS
    }
}

/// How much of a stone's thickness a chunk gets.
///
/// **The stones were the most expensive thing in the frame, and nobody
/// knew.** World `night` at noon, 1280x720, render distance 13, MSAA 4 on a
/// GTX 1050 Ti, with the player's own `relief_chunks = 8`: the whole cut-out
/// pass took 1.79 ms of a 3.06 ms GPU frame, and drawing the loose stones as
/// flat quads (`relief_chunks = 0`) took it to 0.93 -- **0.86 ms, 48% of the
/// pass and 28% of the frame, for pebbles**. The leaves were 0.58 of it and
/// all the grass past forty blocks 0.20. Measured by ablation because the
/// pass is not fragment-bound and not fill-bound either: the speck hunt,
/// which replaces the whole fragment shader with a flat colour, takes it
/// only to 1.56, and a quarter of the pixels only to 1.36. It is triangles,
/// and a stone is 116 to 216 of them (`engine::relief`).
///
/// The cost is all in the stops past the default: 0.14 ms at four chunks,
/// 0.48 at six, 0.86 at eight. Which is the shape of the thing -- area grows
/// with the square of the line -- and also the shape of the argument, since
/// a stone at six chunks is four pixels across and its crown is a quarter of
/// one.
///
/// So the line the setting moves stays where the player put it, and what it
/// carries out there is the silhouette in one tier rather than two
/// (`Relief::slab`, 47% fewer triangles). Full relief ends at
/// [`RELIEF_CHUNKS`] -- the default, and the distance that was measured as
/// the last at which a rim is more than a pixel.
///
/// Rejected, and why:
///
/// * **Dropping the stops past four.** Honest about the cost and a loss to
///   the player: at eight chunks a slab still reads as a stone lying in the
///   grass where a flat quad reads as a stain, which is the whole complaint
///   the relief was written for.
/// * **Back-face culling the relief, or filing its facets under the six
///   face directions the way the terrain is** (`renderer::solid_ranges_facing`).
///   Both take away triangles the rasteriser was going to reject anyway, and
///   this repository has already measured that as worth nothing: the facing
///   rule cut 15% of the solid pass's triangles for 0.005 ms.
/// * **The model as it shipped before the seams** -- one quad for the rim's
///   whole top, sides carried across a line. Counted on the real pictures it
///   is 97 quads to the exact surface's 68 for a pebble at the second tier:
///   the saving was the top, and the tops are not where the quads are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StoneDetail {
    /// The flat quad the game drew before stones had a thickness.
    #[default]
    Flat,
    /// The silhouette one texel thick: `Relief::slab`.
    Slab,
    /// The two-tier surface: `Relief::drawn`.
    Full,
}

/// How much thickness a chunk `distance_chunks` away should be meshed with,
/// given the player's line and what it was meshed with before.
///
/// Two lines, each with `inside_line`'s hysteresis, so neither can flicker
/// as a player walks the boundary. A setting nearer than [`RELIEF_CHUNKS`]
/// is the whole of the answer -- there is no band left for the slab, and a
/// player who moved the line in asked for less, not for a cheaper more.
///
/// **What the second line costs is a second ring of remeshes**, and that is
/// written down rather than dressed up: a player who has moved the setting
/// out now crosses two boundaries instead of one, so the ring at four chunks
/// rebuilds where it used to sit still. It goes through the ordinary dirty
/// queue on the mesher's own budget, like the ring at the player's line that
/// was always there, and it is the chunks at four chunks rather than at
/// eight -- a quarter of the ring, since a ring's length grows with its
/// radius.
pub fn stones_at(distance_chunks: f32, relief_chunks: i32, current: StoneDetail) -> StoneDetail {
    if !inside_line(distance_chunks, relief_chunks, current != StoneDetail::Flat) {
        return StoneDetail::Flat;
    }
    let full_line = relief_chunks.min(RELIEF_CHUNKS);
    if inside_line(distance_chunks, full_line, current == StoneDetail::Full) {
        StoneDetail::Full
    } else {
        StoneDetail::Slab
    }
}

/// The setting's value for "see-through at any distance": further than any
/// render distance reaches, so it needs no case of its own anywhere a
/// distance is compared with it.
pub const LEAVES_SEE_THROUGH_EVERYWHERE: i32 = 1000;

/// Whether a chunk `distance_chunks` away keeps its canopy see-through --
/// cut out, with the insides of its crowns -- or has it meshed as a solid
/// shell drawn in the opaque pass. `leaf_chunks` is
/// `ClientSettings::transparent_leaves_chunks`: zero is solid everywhere,
/// `LEAVES_SEE_THROUGH_EVERYWHERE` see-through everywhere.
///
/// **Decided at the mesher, with a chunk of hysteresis, and not in the
/// shader or the draw.** Three places the line could be:
///
/// * *In the shader, by distance* -- no `discard` past the line, a filled
///   hole instead. One pipeline and no remesh, and the worst of both: a
///   shader that *can* discard loses early-Z on every fragment it runs,
///   near or far, so the far canopy saves nothing, and the crowns keep
///   their insides.
/// * *In the draw, by chunk distance* -- what the renderer did before this
///   was a setting: a hidden line at 0.45 of the view distance past which
///   a chunk's leaf range went through the opaque pipeline. Instant and
///   free to move, and it could not touch the geometry: a solid crown
///   still carried every face between two of its own leaf cells, which a
///   solid crown never shows -- half the canopy's triangles in the
///   benchmark wood (see the CHANGELOG).
/// * **At the mesher (chosen).** Past the line a chunk is rebuilt with its
///   crowns as shells -- the rule a coarse chunk has always used
///   (`mesh::face_visible`) -- and the mesh itself says its leaves are
///   solid, so the renderer draws what was built and a shell is never cut
///   out (a cut-out shell shows sky through its holes, into a hollow tree).
///   The price is the stones' price: a ring of chunks rebuilt as the player
///   walks, through `restripe_detail_levels`, which the hysteresis keeps
///   from being one chunk on the line rebuilt at every step.
pub fn leaves_see_through_at(distance_chunks: f32, leaf_chunks: i32, current: bool) -> bool {
    leaf_chunks >= LEAVES_SEE_THROUGH_EVERYWHERE || inside_line(distance_chunks, leaf_chunks, current)
}

/// How far out, in chunks, a see-through crown keeps its inside: the faces
/// between two of its own leaf cells. Past it a see-through crown is still
/// cut out -- its holes, its ragged silhouette -- but only its outside is
/// built, the rule a solid shell has always had (`mesh::face_visible`).
///
/// **Why there is a line at all: ULTRA paid for the inside of every crown
/// in the world, and nobody can see it far off.** The owner's broadleaf wood
/// at ULTRA (1920x1080, MSAA 8, soft shadows, GTX 1050 Ti) sent 1.68 million
/// triangles through the cut-out pass, which draws both sides of every
/// quad. ULTRA's leaves are see-through *everywhere*, so every crown out to
/// the edge of a twenty-four chunk world carried its inside.
///
/// **What it takes and what it changes**, on a patch of oak wood 33 chunks
/// square meshed the way ULTRA meshes it
/// (`leaf_distance_repro::what_the_cut_out_pass_is_made_of_at_ultra`): the
/// cut-out leaves go from 2.98 million triangles to 2.03 (past eight chunks
/// 1.96 to 1.10, 44%), and the pictures from the floor of the wood and
/// looking up into it are the same to the byte. From twenty-six blocks over
/// the crowns 0.12% of the pixels move, all on the horizon under the fog, by
/// six levels in 255 on average -- a speck of sky where two sub-pixel holes
/// happened to line up through a crown that is now hollow.
///
/// **And what it is worth, which is less than the triangles promise.** In
/// the owner's wood the pass went from 7.09 ms to 6.42 on one binary, for
/// 16% of its triangles: the far crowns are small and mostly fail the depth
/// test. The pass is mostly *fragments* -- on the same seat, the flat-colour
/// speck hunt takes it to 3.22 ms, half the resolution to 4.34, one sample
/// instead of eight to 4.88, and the leaves sent through the solid pass
/// instead (`transparent_leaves_chunks = 0`) to 2.92 -- so the next saving is
/// in what a near leaf fragment costs, not in how many far ones there are.
///
/// **Six, because it is where a hole stops being a hole.** The leaf picture
/// is 32 texels a block and a hole in it two or three of them; at 95 degrees
/// and 1080 lines that is under a pixel from forty-five blocks, and by a
/// hundred the mip chain has averaged it into the colour of the leaf -- the
/// same arithmetic that made six the setting's default. A line of sight
/// into a crown is a hole in its outside, and past this there is none to
/// look through: the inside was being drawn behind a wall. Nearer than six
/// every crown keeps its inside whatever the setting, because that is
/// where a player looks up through a tree and sees the leaves of the far
/// side of it rather than daylight.
///
/// Three ways to make the far see-through canopy cheaper were weighed:
///
/// * *Pull the ULTRA step's see-through line in to six*, making the far
///   crowns solid shells. The cheapest, and it is the player's setting:
///   ULTRA says see-through everywhere, and a setting that silently means
///   six is a setting that lies. It also moves the triangles into the solid
///   pass rather than taking them away.
/// * *Leave the insides and draw the far canopy at a lower density* -- no
///   lower density exists for a voxel crown that is not a different crown.
/// * **Drop the inside past six and keep everything else (chosen).** The
///   silhouette is still cut out, the setting still means what it says,
///   and what goes is geometry nothing can reach.
///
/// `PRIMITIVE_OPT_CROWN_INSIDES=<chunks>` moves it (`opt::crown_insides`),
/// and `=1000` is the frame before it, for a before-and-after on one build.
pub const CROWN_INSIDES_CHUNKS: i32 = 6;

/// Whether a see-through crown `distance_chunks` away is built with its
/// inside, given whether it was last built with it -- the Schmitt trigger
/// every other line here has (`inside_line`), so a chunk on the line is not
/// rebuilt at every step. Asked only of a chunk whose canopy is see-through:
/// a shell has no inside at any distance.
pub fn crowns_keep_insides_at(distance_chunks: f32, current: bool) -> bool {
    let line = crate::engine::opt::crown_insides(CROWN_INSIDES_CHUNKS);
    line >= LEAVES_SEE_THROUGH_EVERYWHERE || inside_line(distance_chunks, line, current)
}

/// Blocks per coarse cell at `level`, horizontally and vertically.
pub fn cell_size(level: u8) -> (usize, usize) {
    CELL[(level as usize).min(MAX_LEVEL as usize)]
}

/// What level a chunk `distance` chunks away should be meshed at, given
/// the level it is currently built at.
///
/// `lod_chunks` is the setting: the distance at which the first coarse
/// band starts, with each further band one multiple further out. Zero
/// turns the whole thing off, and that is a real answer rather than a
/// disabled feature -- a small render distance never reaches the first
/// threshold either.
///
/// `current` is what the chunk is built at now, and it is what makes
/// this a Schmitt trigger rather than a comparison: a chunk only becomes
/// coarser once it is a chunk *past* the threshold, and only becomes
/// finer once it is a chunk inside it. See `HYSTERESIS`.
pub fn level_at(distance_chunks: f32, lod_chunks: i32, current: u8) -> u8 {
    if lod_chunks <= 0 {
        return 0;
    }
    let mut level = 0;
    for step in 1..=MAX_LEVEL {
        let threshold = lod_chunks as f32 * step as f32;
        // Coming from inside, the bar is higher; from outside, lower.
        let bar = if current >= step {
            threshold - HYSTERESIS
        } else {
            threshold + HYSTERESIS
        };
        if distance_chunks < bar {
            break;
        }
        level = step;
    }
    level
}

/// The skyline at and above which a chunk counts as mountain for
/// `band_start`: thirty-two blocks over the sea.
///
/// Leaves are in the skyline, so a forest on the plain has to stay under
/// it: plains ground stands at most seventeen over the sea and a crown
/// a dozen over that. Around the benchmark's shore 8 of the 373 nearest
/// chunks are over the line; around the highest ground near spawn, 312.
pub const TALL_SKYLINE: i32 = SEA_LEVEL + 32;

/// How much of the setting a mountain's first band starts at.
const TALL_SHARE: f32 = 0.5;

/// The nearest a mountain's first band may start, in chunks, unless the
/// setting itself is nearer. Sixty-four blocks: past the reach of
/// anything a player is doing, and the smallest value the setting row
/// offers, so no mountain goes coarser than a player could have asked for.
const TALL_FLOOR: i32 = 4;

/// Where a chunk's first coarse band starts, given the setting and the
/// chunk's skyline (`Neighbourhood::ceiling`).
///
/// **A mountain leaves full detail nearer than a meadow does**, because
/// that is where the triangles are. With the world 256 tall and the
/// ranges ninety blocks over the sea, the same render distance centred
/// on the highest ground near spawn (seed 4242) meshes 6.1 million
/// triangles where the benchmark's shore meshes 3.5
/// (`arena::world_cost::what_the_mountains_cost_band_by_band`). Of the
/// solid pass there the full-detail band is a third, and it is where a
/// hillside costs most for least: a chunk of slope is 3.0k triangles at
/// full detail and 1.2k at 2x2, a bare peak 3.1k and 1.0k -- where a
/// chunk of meadow goes from 2.2k to 0.9k.
///
/// **The cell does not get coarser, only nearer**, and that is measured
/// too. The same mountain, every chunk of the first coarse band meshed at
/// every cell, solid triangles in thousands:
///
/// ```text
///                     2x2    4x4   2x2x2   4x4x2    8x8
/// slopes  (sea+32..64) 1007   1214    1008    1269   1410
/// peaks   (sea+64 up)   100     70      78      69     67
/// ```
///
/// A slope is walls, and a bigger cell stands as tall as the tallest
/// column it swallows (see `CELL`), so it grows walls faster than it
/// saves tops -- the meadow's finding, made worse by relief. Only bare
/// peaks gain from a bigger cell, and there are few enough of them that
/// giving them 4x4 buys about 1% of the pass. Not worth a second rule.
///
/// **What the two numbers were chosen by**, solid triangles over the same
/// 1793 chunks, the bands where the setting puts them against the bands a
/// mountain gets:
///
/// ```text
///                              highest ground     benchmark shore
/// setting alone                3347k              2144k
/// sea+32, half the setting     2968k  -11%        2130k  -0.7%   <- shipped
/// sea+24, 0.4 of the setting   2867k  -14%        2084k  -2.8%
/// sea+42, half the setting     2990k  -11%        2136k
/// ```
///
/// Twenty-four over the sea saves a little more in the mountains, and it
/// does it by catching forests on the plain -- the shore loses three
/// times as much, which is a meadow's crowns going blocky seventy blocks
/// from a player who never went near a hill. Thirty-two leaves the shore
/// all but untouched; forty-two gives up part of the mountain for nothing.
///
/// **The skyline rather than the relief**, because the skyline is free:
/// `Neighbourhood::fill` works it out for its own reasons, and the relief
/// would need every column's surface found. What that costs is a high
/// plateau being coarsened sooner than it strictly needs to -- a little
/// picture on the rare flat top, and nothing else.
///
/// **Seams need nothing new.** A chunk's mesh depends only on its own
/// level, and a coarse chunk beside a fine one is hole-free whatever the
/// two levels are (see the module note), so a mountain going coarse
/// before the valley beside it is one more pair of levels meeting.
pub fn band_start(lod_chunks: i32, skyline: i32) -> i32 {
    band_start_with(lod_chunks, skyline, TALL_SKYLINE, TALL_SHARE)
}

/// `band_start` with its two numbers given, so the measurement that chose
/// them can walk the alternatives over the same chunks.
pub(crate) fn band_start_with(lod_chunks: i32, skyline: i32, tall_from: i32, share: f32) -> i32 {
    if lod_chunks <= 0 || skyline < tall_from {
        return lod_chunks;
    }
    let nearer = (lod_chunks as f32 * share).round() as i32;
    nearer.max(lod_chunks.min(TALL_FLOOR))
}

/// Whether tufts of grass, flowers and loose stones are meshed at all at
/// this level.
///
/// **This is the whole of what the second band is**, since both bands
/// coarsen the ground by the same 2x2 (see `CELL`).
///
/// **They are not simplified, they are dropped**, and the reason is that
/// there is nothing to simplify: a tuft is two crossed quads with a
/// mostly-empty texture, and half a tuft is not a cheaper tuft. A field
/// is a tuft every three columns, which makes them the densest thing in
/// the world by count and the least worth having at range.
///
/// Kept in the first coarse band and dropped in the second, on purpose:
/// with the stock settings the second band starts twenty chunks out --
/// three hundred and twenty blocks, where a tuft is two pixels tall and,
/// at a render distance of 24, the fog has taken a third to a half of the
/// colour (it begins at three quarters of the streamed reach; see
/// `ClientSettings::fog_range`). The first band starts at ten
/// chunks, where a tuft is still four pixels and its disappearance would
/// be a line moving through the grass in front of the player.
///
/// This is a floor and not a replacement for `detail_distance`, which
/// the player sets and which can be nearer than this.
pub fn keeps_sprites(level: u8, quality: Quality) -> bool {
    match quality {
        // Nothing is dropped: the far band differs from the near one
        // only in that there is nothing left to differ in. A player who
        // set this asked for the picture.
        Quality::Fine => true,
        Quality::Normal => level < 2,
        // Dropped from the first band as well, which is where the grass
        // actually costs something: a field is a tuft every third
        // column, and ten chunks out that is thousands of quads for two
        // pixels each.
        Quality::Coarse => level < 1,
    }
}

/// How much a coarse chunk is allowed to give up.
///
/// **Three steps rather than a number**, because the decision a player
/// is making is "I would rather have the picture" or "I would rather
/// have the frames", and 0.7 is not that sentence.
///
/// What each step is made of is measured rather than invented -- see
/// `CELL` for the geometry and `Neighbourhood::mark_coarse` for the
/// light:
///
/// * `Fine` keeps the **real lighting** on coarse chunks. That is the
///   expensive half to give up: flat light is what lets the greedy
///   mesher weld neighbouring faces at all, and without it coarsening
///   the blocks alone measured 7% of the solid pass instead of 48%. It
///   is also the half a player can *see* -- a gradient across a distant
///   hillside -- so it is the one the top setting keeps.
/// * `Normal` is what the feature was built as: flat light, and the
///   grass stops at the second band.
/// * `Coarse` drops the grass at the first band too. Nothing else is
///   made coarser, because everything else that could be was measured
///   and came out *worse* (4x4 and 2x2x2, both under `CELL`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Fine,
    /// What the feature was built as, and what a player who never opens
    /// the settings gets.
    #[default]
    Normal,
    Coarse,
}

impl Quality {
    /// Every step, in the order the settings row walks them.
    pub const ALL: [Quality; 3] = [Quality::Fine, Quality::Normal, Quality::Coarse];

    /// Whether a coarse chunk keeps the light it really has.
    ///
    /// See the note on the enum: this is the half of the saving that
    /// matters and the half that shows, which is why it is what the top
    /// step buys back.
    pub fn flat_light(self) -> bool {
        !matches!(self, Quality::Fine)
    }

    /// What it is called in a message.
    ///
    /// **Only tests read it**: the settings file writes the name serde
    /// derives, and the interface looks up a translated phrase by the
    /// variant (`Msg::LodFine` and friends). It is here because a test
    /// that fails saying "false is not true" is worse than one that
    /// names the step it was asking about.
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            Quality::Fine => "fine",
            Quality::Normal => "normal",
            Quality::Coarse => "coarse",
        }
    }
}

/// Whether a block is a tree's wood, which coarsening carries through at
/// full resolution instead of folding it into its cell.
///
/// **A trunk was the one thing a coarse cell turned into a post.** A log
/// counted toward the cell's material like rock, so in every layer of a
/// 2x2 cell where the trunk was the only solid block, the other three
/// cells became log as well: a one-block trunk stood as a 2x2 column, and
/// every pocket of air a tapering crown leaves beside its trunk filled
/// with bark, so brown cubes stood out of the top and sides of the
/// leaves. Ten chunks out that was behind the fog. Once a mountain left
/// full detail at half the setting (`band_start`), it was drawn on every
/// fir on a slope ninety blocks from the player -- the likeliest reading
/// of the report's bare brown posts standing on the rock.
/// `renderer::lod_repro` photographs it.
///
/// **Carried, like the leaves, and not counted.** Carried, a trunk is
/// exactly as thick as it is. Not counted, the air beside it stays air
/// unless something else solid shares the cell. Carried but still
/// counted would keep the trunk and fill the air round it with bark
/// anyway -- that half is the post.
///
/// The seam does not notice. Its rule is that no solid block the chunk
/// next door culls against may disappear (see the module note), and a
/// carried log is the real log.
///
/// Branch pieces for the same reason and a worse symptom: they are not
/// cubes, so they fell into "everything else" and became the cell's rock,
/// or air -- a far tree with no limbs.
fn carried_whole(id: BlockId) -> bool {
    primitive_shared::wood::is_log(id) || matches!(block_kind(id), BLOCK_LOG | BLOCK_BIRCH_LOG | BLOCK_STRIPPED_LOG) || is_branch(id)
}

/// Rewrites a chunk's own cells so that each `cell_size` block of them
/// holds one material and one light level.
///
/// Runs on a mesher worker, between the fill and `build_mesh`, on the
/// pooled neighbourhood -- so it is allowed to destroy what it is given.
///
/// **The padding ring is deliberately untouched.** See the module note:
/// it is what makes a seam between two levels hole-free without either
/// chunk knowing what the other was meshed at.
pub fn coarsen(cache: &mut Neighbourhood, level: u8, quality: Quality) {
    coarsen_cells(cache, cell_size(level), keeps_sprites(level, quality), quality.flat_light());
}

/// `coarsen` with the cell given outright rather than looked up by level.
///
/// Split out so a measurement can put any cell over the same chunk --
/// "would 4x4 pay on a mountain" is a question about this loop, and
/// answering it by editing `CELL` and rebuilding is how a number stops
/// being re-measured.
pub(crate) fn coarsen_cells(
    cache: &mut Neighbourhood,
    (horizontal, vertical): (usize, usize),
    sprites: bool,
    flat_light: bool,
) {
    if horizontal <= 1 && vertical <= 1 {
        return;
    }
    // Lit flat from here on -- unless the player asked for the picture.
    // Not a side effect of coarsening but half of it: see `flat_lit` in
    // `build_mesh` for the measurement that says the blocks alone are
    // worth 7% where the pair is worth 48%.
    if flat_light {
        cache.mark_coarse();
    }
    // Above the chunk's own skyline there is nothing to coarsen, and --
    // more to the point -- nothing that has been *filled*: `fill` copies
    // planes up to the ceiling and one more, and leaves the rest holding
    // whatever the last chunk to borrow this buffer put there.
    let ceiling = cache.ceiling().clamp(0, CHUNK_SIZE_Y as i32) as usize;

    // Tallies for one coarse cell: a handful of entries at the sizes in
    // `CELL`, so a linear scan of a tiny vector beats a hash map by a
    // wide margin -- and it is cleared rather than rebuilt, so a chunk
    // costs no allocation at all.
    let mut tally: Vec<(BlockId, u32)> = Vec::with_capacity(16);

    let mut y0 = 0;
    while y0 < ceiling {
        let y1 = (y0 + vertical).min(ceiling);
        for z0 in (0..CHUNK_SIZE_Z).step_by(horizontal) {
            let z1 = (z0 + horizontal).min(CHUNK_SIZE_Z);
            for x0 in (0..CHUNK_SIZE_X).step_by(horizontal) {
                let x1 = (x0 + horizontal).min(CHUNK_SIZE_X);

                tally.clear();
                // Light is taken at its **brightest**, per channel. The
                // cell that decides how a coarse face is lit is the open
                // one in front of it; averaging in the dark rock behind
                // would put a shadow on daylit ground, and -- because
                // the merge only joins faces that agree exactly -- a
                // gradient across a coarse cell is also a merge that
                // does not happen, which is the whole point of this.
                let (mut sky, mut glow) = (0u8, 0u8);
                for y in y0..y1 {
                    for z in z0..z1 {
                        for x in x0..x1 {
                            let (id, light) = cache.own_cell(x, y, z);
                            sky = sky.max(light & 0x0F);
                            glow = glow.max(light >> 4);
                            // Wood does not vote: a trunk alone in its
                            // layer would win the cell and grow into a
                            // post. See `carried_whole`.
                            if !is_opaque(id) || carried_whole(id) {
                                continue;
                            }
                            match tally.iter_mut().find(|(seen, _)| *seen == id) {
                                Some((_, count)) => *count += 1,
                                None => tally.push((id, 1)),
                            }
                        }
                    }
                }
                let light = sky | (glow << 4);
                // The commonest material. `max_by_key` keeps the last
                // of equal maxima, and the scan order is fixed, so a
                // tie is broken the same way every time the chunk is
                // remeshed -- which is what stops a distant hillside
                // changing colour whenever something near it is
                // dirtied.
                let fill = tally
                    .iter()
                    .max_by_key(|(_, count)| *count)
                    .map(|(id, _)| *id);

                for y in y0..y1 {
                    for z in z0..z1 {
                        for x in x0..x1 {
                            let (id, _) = cache.own_cell(x, y, z);
                            // Tufts and loose stones first, because a
                            // tuft is a cutout too and the test below
                            // would keep it for the wrong reason.
                            let replacement = if is_cross(id) || is_flat(id) {
                                // A tuft, a flower, a loose stone.
                                if sprites {
                                    id
                                } else if primitive_shared::types::stands_in_water(id) {
                                    // ...and a stem of kelp, which is the
                                    // sea as well as a plant
                                    // (`types::BLOCK_KELP`). Dropped to air
                                    // it was a dry shaft down through the
                                    // distant sea, with the surface drawn
                                    // round the inside of it.
                                    primitive_shared::types::BLOCK_WATER
                                } else {
                                    BLOCK_AIR
                                }
                            } else if carried_whole(id) {
                                // A trunk, a limb: as thick as it is.
                                id
                            } else if is_liquid(id) || is_cutout(id) {
                                // **Water and leaves are carried
                                // through untouched**, at full
                                // resolution, and this is the "coarsen
                                // only the solid pass" half of the
                                // decision. A sea whose surface moved a
                                // block would show a step across the
                                // whole horizon; a canopy flattened into
                                // cubes emits *more* faces than it
                                // saves, because leaves against
                                // identical leaves are drawn once each
                                // rather than culled (see
                                // `mesh::face_visible`), so a solid blob
                                // of them is a blob with its insides
                                // drawn.
                                id
                            } else {
                                // Everything else becomes the coarse
                                // cell's material -- including the air
                                // inside it, which is what makes the
                                // drawn volume a superset of the real
                                // one and the seam hole-free.
                                //
                                // With nothing opaque in the cell that
                                // means air: a lone campfire or chest
                                // three hundred blocks out is a couple
                                // of pixels and a dozen quads.
                                fill.unwrap_or(BLOCK_AIR)
                            };
                            cache.set_own_cell(x, y, z, replacement, light);
                        }
                    }
                }
            }
        }
        y0 += vertical;
    }
}

#[cfg(test)]
#[path = "lod_tests.rs"]
mod tests;
