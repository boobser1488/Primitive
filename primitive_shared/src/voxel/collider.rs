//! **What this game's blocks are to a body**: the boxes the engine's sweep
//! (`bad_engine_voxel::collide`) walks into, and which of them are never
//! stepped onto.
//!
//! The sweep, the walk over the cells and the overlap tests are the engine's
//! since Bad Engine step 7; they were `physics.rs`'s before, and the client's
//! alone. What a block's boxes are stayed the game's, and it lives here --
//! in the shared crate, not the client -- so that the client's collider and
//! anything the server asks of a body read one answer: [`BodyBoxes`].

pub use bad_engine_voxel::collide::{
    for_each_box, for_each_overlap, overlaps, overlaps_any, sweep_axis, BoxSource, CellColumn, Cells, Contact, Corner,
    Region, CONTACT_SKIN,
};

use crate::geometry::{for_each_block_box, BOX_OVERHANG};
use crate::types::{block_kind, BlockId, BLOCK_PALM_TRUNK};

/// This game's blocks as boxes: `geometry::for_each_block_box`, with a
/// palm's trunk tagged **bark** -- walked into like anything else and never
/// stepped or lifted onto.
///
/// "когда пытался залезть на пальму от 1 шага влез почти на верхушку с
/// огромной скоростью". A palm's trunk is collided as quarter-cell slices
/// that move sideways with its lean (`palm::trunk_slices`), so its side is a
/// staircase of treads a sixteenth wide and a quarter high -- and a quarter is
/// under `PLAYER_STEP_HEIGHT`. Walking into it zeroed the speed along the
/// lean; the next frame's travel, re-accelerating from nothing, was shorter
/// than the offset to the next slice, so `try_step`'s "the move has to finish
/// up there" held and the player went up a quarter. Every frame or two: four
/// and three-quarter blocks in twenty-two frames, measured, with the client
/// honestly reporting ground under its feet the whole way -- which is why
/// the server's ascent check never said a word.
///
/// Three ways out were weighed:
///
/// * *One box per cell for stepping, the slices for walking into.* A player
///   would then step onto the air beside a lean, the invisible ledge the
///   slices were brought in to remove.
/// * *A minimum tread for any step* -- nothing narrower than some fraction
///   of the collider can be stepped onto. It is a new number every solid in
///   the game would be measured against, for one trunk, and the half-block
///   slab a player lays against a wall is exactly as narrow at its edge.
/// * **Bark is not a step (chosen).** Nothing in the game climbs a palm --
///   coconuts are shaken down (`docs/player/GUIDE.md`) -- so the trunk is what a wall is
///   to the step, the settle and the escape upward: something to walk into
///   and round. The tag rides out of the one function that already knows a
///   box is a palm's.
///
/// **The wood of every other tree is not bark**, though it is walked into at
/// its shape the same way ("добавь коллизию веткам", `branch`). The ratchet
/// needs treads that climb: a palm's quarter slices stand a quarter apart all
/// the way up. A branch's horizontal wood is centred on the middle of its cell,
/// so its tops lie between nine and sixteen sixteenths of that cell -- two
/// pieces at one height are at most seven sixteenths apart, and the next
/// height is a whole cell further, which no step reaches. What tagging it would
/// cost is real: a limb tapers a sixteenth a piece toward its tip, and a player
/// walking along one toward the trunk would be stopped by every taper.
/// `walking_into_a_tree_from_any_side_never_lifts_a_player_more_than_a_step`
/// holds the argument to the generator's own trees.
///
/// **The ring** ([`BoxSource::OVERHANG`] is `geometry::BOX_OVERHANG`): a
/// leaning palm's bark stands out of the piece it grew in by up to that much,
/// so a player whose collider was wholly in the cell beside a trunk walked
/// through the lean, because that cell was all the walk looked at. The ring
/// is asked for palms, bodies and carcasses and nothing else, and their boxes
/// are handed over only where they reach into the region: the step-up lifts
/// onto any box top within a step and asks no more, and a slice a quarter of
/// a cell tall standing beside the player is not something to be lifted onto.
#[derive(Clone, Copy, Debug, Default)]
pub struct BodyBoxes;

impl BoxSource for BodyBoxes {
    const OVERHANG: f32 = BOX_OVERHANG;

    // `always`, not `inline`: as a call per cell this was 15% of a player's
    // update -- `bad_engine_voxel::collide::for_each_box` has the numbers.
    #[inline(always)]
    fn cell_boxes(
        &self,
        block: BlockId,
        [bx, by, bz]: [i32; 3],
        ring: bool,
        region: &Region,
        near: impl Fn(i32, i32, i32) -> BlockId,
        visit: &mut impl FnMut(Corner, Corner, bool),
    ) {
        if block_kind(block) == BLOCK_PALM_TRUNK {
            for_each_block_box(block, bx, by, bz, near, |bmin, bmax| {
                if region.reaches_in(bmin, bmax) {
                    visit(bmin, bmax, true);
                }
            });
            return;
        }
        // ...and a body, which lies along its cell and out of it at the
        // ends (`corpse`): walked into and stood on at the figure, on
        // the lip under it (`geometry::for_each_block_box`), from the
        // cell beside it as much as from its own. Not bark: a body is
        // stepped onto, like a pack.
        // ...and a carcass, which lies along its cell the same way
        // (`carcass`): a deer's head out over the next cell is stood
        // on and walked into where it is drawn.
        if crate::corpse::lies_along(block) || crate::types::is_carcass(block) {
            for_each_block_box(block, bx, by, bz, near, |bmin, bmax| {
                if region.reaches_in(bmin, bmax) {
                    visit(bmin, bmax, false);
                }
            });
            return;
        }
        if ring {
            return;
        }
        // **A piece of branch is its wood**, a post and an arm to each
        // piece beside it, read off the cells round it
        // (`geometry::for_each_block_box`). Inside its own cell, so not
        // in the ring -- and not bark: see the note on this type.
        // ...and a step is its tread and its riser, for the same
        // reason: its `block_box` is the whole cell, a metre wall the
        // step-up would never ride (`geometry::step_boxes`).
        if crate::types::is_branch(block) || crate::types::is_step(block) {
            for_each_block_box(block, bx, by, bz, near, |bmin, bmax| {
                visit(bmin, bmax, false);
            });
            return;
        }
        // **The block's box, not its cell.** This was built
        // here out of `collision_height` and two literal ones,
        // which said that everything solid is as wide as its
        // cell -- and one block is not. A drying rack is a
        // frame of poles two and a half sixteenths deep
        // standing in the middle of its cell, and a tanner
        // could not walk past their own rack: they could see
        // straight through it and it stopped them like stone.
        // Reported as "the rack has the collision of a full
        // block when it is smaller".
        //
        // Asking `geometry::block_box` instead is also what
        // keeps the height right -- a campfire is a quarter of
        // a cell and a backpack half, and reading either as a
        // boolean would stand a player in mid-air over their
        // own pack. One function answers both, and it is the
        // one the server answers placements with.
        //
        // **...and every box of it, not the box round them**
        // (`geometry::for_each_block_box`, which is `block_box` for
        // a block of one box). A cell of a lean-to is the boughs and
        // posts it holds, a pile of logs is its logs, a standing
        // torch is its pole; the box round them was a solid cube of
        // the cell to this collider while the server's
        // (`body_fits`) walked the boxes themselves. The lean-to was
        // where it showed: fifteen cells each solid to its outermost
        // bough, a stepped heap a body walked up the side of and
        // could not walk under -- "коллизия сейчас пирамидой".
        for_each_block_box(block, bx, by, bz, near, |bmin, bmax| {
            visit(bmin, bmax, false);
        });
    }
}
