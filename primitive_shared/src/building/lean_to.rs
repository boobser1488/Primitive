//! **The lean-to as a thing of fifteen cells**: a shelter of spruce boughs
//! three cells long, three wide and two high, whose one model is drawn by the
//! cell in its middle and whose every cell collides as the part of it it holds.
//!
//! "какого хера шалаш размером с 2 блока и не имеет нормальной модели?" made
//! it a debris hut -- a ridge propped in a fork and pitched to the ground, ribs,
//! courses of leaves -- and the owner, having stood in front of one, asked for
//! the other half of what a shelter is for: "коллизия сейчас пирамидой, нужна
//! по форме модели: под навесом можно стоять", and boughs, not autumn leaves.
//! So it is what the bushcraft manuals call a lean-to with a canopy: **four
//! posts and two crossbars** holding a flat roof of boughs over the front, its
//! **sides and back pitched down to the ground** in courses of boughs, a stick
//! thrown over each side to hold them, and a **bed of boughs** inside.
//!
//! ## The size, and the shapes rejected
//!
//! **Three cells long, three wide, two high over the front two rows**, as the
//! hut it replaces was, because the fifteen cells are written into every id
//! (`PARTS`) and a hut that changed its cells would be a save that changed
//! its meaning. The canopy's frame is thirty sixteenths up -- a body of 1.8 on
//! the bed's sixteenth has its head at 29.8 -- over the mouth's row and the
//! front of the anchor's, a cell and a fifth of standing room; behind that the
//! back comes down to the ground across the tail, which has no top row, and
//! the sides come down a cell out on either hand.
//!
//! * *The debris hut it was* -- an A three wide to a ridge at 1.7. Under an A
//!   the headroom falls off either side of the ridge as fast as the roof
//!   does, and a body 0.6 across needs 1.8 over all of it: a ridge at 2.7,
//!   three rows of cells. It was walked into as a heap -- columns stepping up
//!   its sides that a body climbed like stairs.
//! * *A lean-to proper*, one slope from a high front to the ground behind:
//!   the same arithmetic along its length. A slope that is two cells high at
//!   the front and on the ground three cells back is 1.6 a body's depth in.
//! * **A flat canopy, sides and back pitched (chosen)**: the headroom is flat
//!   where a body stands, and the pitched sides are the walls.
//!
//! ## Which cell is which
//!
//! Every cell says which of the fifteen it is in its own id, the rack's
//! arrangement (`types::RACK_TOP`): the facing takes the two orientation
//! bits, and the four bits the hut spends on its part are the third variant
//! bit (`BED_HEAD`) and the three a furniture's wood takes (`WOOD_MASK`) --
//! a hut is not wooden furniture and never wet (`wet::gets_wet`). The two
//! cells a body lies across are the parts whose wood bits are nought, so the
//! mouth reads as the foot of a bed and the middle as its head, and
//! `types::bed_partner` pairs them without knowing about huts.
//!
//! **The middle cell is the anchor**: it draws the whole model
//! (`mesh::lean_to_block` in the client) and keys the sleeper. Not the mouth,
//! the cell a player puts down: every part of the hut is within one cell of
//! the middle, which is as far as the mesher can see round a cell.

use crate::types::{block_facing, block_kind, faced, BlockId, Facing, BED_HEAD, BLOCK_LEAN_TO, WOOD_HIGH_BIT, WOOD_LOW_SHIFT};

/// A sixteenth of a cell: every number below is written in them, as the
/// model is (`assets/models/furniture/lean_to.bbmodel`).
const T: f32 = 1.0 / 16.0;

/// Every bit of an id that says which part of the hut a cell is.
pub const PART_MASK: BlockId = (0b11 << WOOD_LOW_SHIFT) | WOOD_HIGH_BIT | BED_HEAD;

/// The fifteen parts: a part's number, and where its cell is from the
/// anchor as the model is written -- across (the model's x), up, and along
/// (the model's z, toward the mouth). The model is written with the mouth
/// toward +z, the way a bed is written with its foot there (`bed_quarters`
/// in the client's mesh), and turned by the same count.
///
/// Numbers 0 and 8 are the mouth and the anchor, the foot and the head of
/// the bed the hut is; the rest are the walls and the roof.
pub const PARTS: [(u8, (i32, i32, i32)); 15] = [
    (0, (0, 0, 1)),
    (8, (0, 0, 0)),
    (1, (-1, 0, 1)),
    (2, (1, 0, 1)),
    (3, (-1, 0, 0)),
    (4, (1, 0, 0)),
    (5, (-1, 0, -1)),
    (6, (0, 0, -1)),
    (7, (1, 0, -1)),
    (9, (-1, 1, 1)),
    (10, (0, 1, 1)),
    (11, (1, 1, 1)),
    (12, (-1, 1, 0)),
    (13, (0, 1, 0)),
    (14, (1, 1, 0)),
];

/// The part number's bits, where an id carries them: the low three in the
/// wood bits ten, eleven and fifteen, the fourth in `BED_HEAD`.
const fn part_bits(part: u8) -> BlockId {
    let mut bits = 0;
    if part & 1 != 0 {
        bits |= 1 << WOOD_LOW_SHIFT;
    }
    if part & 2 != 0 {
        bits |= 1 << (WOOD_LOW_SHIFT + 1);
    }
    if part & 4 != 0 {
        bits |= WOOD_HIGH_BIT;
    }
    if part & 8 != 0 {
        bits |= BED_HEAD;
    }
    bits
}

/// Which part a cell of a hut is, by its bits.
#[inline]
pub fn part_of(id: BlockId) -> u8 {
    let mut part = 0;
    if id & (1 << WOOD_LOW_SHIFT) != 0 {
        part |= 1;
    }
    if id & (1 << (WOOD_LOW_SHIFT + 1)) != 0 {
        part |= 2;
    }
    if id & WOOD_HIGH_BIT != 0 {
        part |= 4;
    }
    if id & BED_HEAD != 0 {
        part |= 8;
    }
    part
}

/// Is this a cell of a lean-to?
#[inline]
pub fn is_lean_to(id: BlockId) -> bool {
    block_kind(id) == BLOCK_LEAN_TO
}

/// Is this cell one of the two a body lies across -- the mouth or the
/// anchor? The rest are walls and roof, and are no bed.
#[inline]
pub fn is_bed_part(id: BlockId) -> bool {
    is_lean_to(id) && id & (PART_MASK & !BED_HEAD) == 0
}

/// Is this the anchor, the cell that draws the hut?
#[inline]
pub fn is_anchor(id: BlockId) -> bool {
    is_lean_to(id) && part_of(id) == 8
}

/// Where this part's cell is from the anchor as the model is written, or
/// `None` for a number that is no part (fifteen) or a cell that is no hut.
#[inline]
pub fn written_offset(id: BlockId) -> Option<(i32, i32, i32)> {
    if !is_lean_to(id) {
        return None;
    }
    let part = part_of(id);
    PARTS.iter().find(|&&(p, _)| p == part).map(|&(_, at)| at)
}

/// How many of the client's `push_box` quarter turns lay the model, written
/// mouth toward +z, with its mouth toward whoever put it down: the bed's
/// count (`bed_quarters` in the client's mesh), because the mouth is where
/// the bed's foot is. Held to the drawing by the client's
/// `a_lean_to_is_drawn_where_it_is_walked_into_whichever_way_it_faces`.
#[inline]
pub fn quarters(facing: Facing) -> u32 {
    match facing {
        Facing::South => 0,
        Facing::East => 1,
        Facing::North => 2,
        Facing::West => 3,
    }
}

/// A place in the anchor's plane turned by `push_box`'s quarter turn: about
/// the middle of the anchor cell, (x, z) to (z, -x) per quarter. `centre`
/// is the middle in the unit the place is written in.
#[inline]
fn turn(quarters: u32, (x, z): (f32, f32), centre: f32) -> (f32, f32) {
    let (cx, cz) = (x - centre, z - centre);
    let (rx, rz) = match quarters % 4 {
        1 => (cz, -cx),
        2 => (-cx, -cz),
        3 => (-cz, cx),
        _ => (cx, cz),
    };
    (rx + centre, rz + centre)
}

/// Where a part's cell is from the anchor, in the world, for a hut facing
/// this way.
#[inline]
pub fn offset(facing: Facing, (across, up, along): (i32, i32, i32)) -> (i32, i32, i32) {
    // Whole cells turn about the anchor's middle as its corner does about
    // nought: turned as the places half a cell further on, then taken back.
    let (x, z) = turn(quarters(facing), (across as f32 + 0.5, along as f32 + 0.5), 0.5);
    (x.floor() as i32, up, z.floor() as i32)
}

/// One cell of a hut facing this way.
#[inline]
pub fn cell(facing: Facing, part: u8) -> BlockId {
    faced(BLOCK_LEAN_TO, facing) | part_bits(part)
}

/// The anchor of the hut this cell belongs to, worked out from its own bits.
#[inline]
pub fn anchor(at: (i32, i32, i32), id: BlockId) -> (i32, i32, i32) {
    let Some(written) = written_offset(id) else {
        return at;
    };
    let (dx, dy, dz) = offset(block_facing(id), written);
    (at.0 - dx, at.1 - dy, at.2 - dz)
}

/// Every cell of a hut whose anchor is at `anchor`, the mouth first and the
/// anchor second.
pub fn cells(anchor: (i32, i32, i32), facing: Facing) -> [((i32, i32, i32), BlockId); 15] {
    PARTS.map(|(part, written)| {
        let (dx, dy, dz) = offset(facing, written);
        ((anchor.0 + dx, anchor.1 + dy, anchor.2 + dz), cell(facing, part))
    })
}

/// Every cell of a hut put down with its mouth at `mouth`: the cell a player
/// clicks is the mouth, and the hut runs back from it, away from them.
pub fn cells_from_mouth(mouth: (i32, i32, i32), facing: Facing) -> [((i32, i32, i32), BlockId); 15] {
    cells(anchor(mouth, cell(facing, 0)), facing)
}

/// The other fourteen cells of the hut this cell belongs to, and what each
/// must be. Empty for anything that is not a hut.
pub fn partners(at: (i32, i32, i32), id: BlockId) -> Vec<((i32, i32, i32), BlockId)> {
    if written_offset(id).is_none() {
        return Vec::new();
    }
    cells(anchor(at, id), block_facing(id)).into_iter().filter(|&(cell, _)| cell != at).collect()
}

/// Is the hut this cell belongs to standing whole? `block_at` answers `None`
/// for a cell nobody has, which is not whole.
pub fn whole(at: (i32, i32, i32), id: BlockId, block_at: impl Fn((i32, i32, i32)) -> Option<BlockId>) -> bool {
    written_offset(id).is_some() && partners(at, id).into_iter().all(|(cell, want)| block_at(cell) == Some(want))
}

// ---- what a body walks into ----
//
// **The model's own boxes where they are square to the world, and its
// pitched courses as columns.** The posts, the bed and the canopy (with the
// crossbars and rafters under it) are boxes in the file and boxes here. A
// pitched course is a slab turned about its foot, and a collider is square
// to the world, so each pitched side is the columns two sixteenths across
// that it passes through, each from the lowest to the highest point of the
// course over it: a shell the thickness of the boughs, with the air under it
// left open. `tools/lean_to_model.py` writes the model and this table
// together, fitted over every point of the model's boxes, and the client's
// `a_lean_to_is_drawn_where_it_is_walked_into_whichever_way_it_faces` holds
// every face of the model inside what collides and every face of what
// collides near the boughs, so an edit of one without the other goes red.
//
// Rejected: *the pitched sides solid down to the ground*, the heap the debris
// hut was walked into as. The space under a side is no room -- it is lower
// than a body -- but solid it was a wall a hand inside the boughs, and a ray
// at the bed through the side's open end stopped at the air over it.

/// Every box of the whole lean-to as the model is written, (from, to) in
/// sixteenths from the anchor cell's corner, with its mouth toward +z.
/// Written by `tools/lean_to_model.py`.
const BOXES: [([f32; 3], [f32; 3]); 166] = [
    ([-1.00, 0.00, 29.00], [1.00, 30.00, 31.00]),
    ([15.00, 0.00, 29.00], [17.00, 30.00, 31.00]),
    ([-1.00, 0.00, 12.00], [1.00, 30.00, 14.00]),
    ([15.00, 0.00, 12.00], [17.00, 30.00, 14.00]),
    ([-2.00, 30.00, 12.00], [18.00, 32.00, 32.00]),
    ([-14.00, 0.00, -12.00], [30.00, 1.75, -10.00]),
    ([-14.00, 0.00, -10.00], [30.00, 4.50, -8.00]),
    ([-14.00, 0.00, -8.00], [-12.00, 7.50, -6.00]),
    ([28.00, 0.00, -8.00], [30.00, 7.50, -6.00]),
    ([2.00, 1.00, -8.00], [6.00, 7.25, -6.00]),
    ([10.00, 1.00, -8.00], [14.00, 7.25, -6.00]),
    ([-8.00, 2.50, -8.00], [2.00, 7.25, -6.00]),
    ([6.00, 2.50, -8.00], [10.00, 7.25, -6.00]),
    ([14.00, 2.50, -8.00], [24.00, 7.25, -6.00]),
    ([-10.00, 2.50, -8.00], [-8.00, 10.25, -6.00]),
    ([24.00, 2.50, -8.00], [26.00, 10.25, -6.00]),
    ([-12.00, 2.50, -8.00], [-10.00, 10.50, -6.00]),
    ([26.00, 2.50, -8.00], [28.00, 10.50, -6.00]),
    ([-16.00, 0.00, -8.00], [-14.00, 2.75, 32.00]),
    ([30.00, 0.00, -8.00], [32.00, 2.75, 32.00]),
    ([-14.00, 0.00, -6.00], [-12.00, 10.00, -4.00]),
    ([28.00, 0.00, -6.00], [30.00, 10.00, -4.00]),
    ([2.00, 3.50, -6.00], [6.00, 10.00, -4.00]),
    ([10.00, 3.50, -6.00], [14.00, 10.00, -4.00]),
    ([-12.00, 4.75, -6.00], [-10.00, 10.50, -4.00]),
    ([26.00, 4.75, -6.00], [28.00, 10.50, -4.00]),
    ([-8.00, 5.25, -6.00], [2.00, 10.00, -4.00]),
    ([6.00, 5.25, -6.00], [10.00, 10.00, -4.00]),
    ([14.00, 5.25, -6.00], [24.00, 10.00, -4.00]),
    ([-10.00, 5.25, -6.00], [-8.00, 10.25, -4.00]),
    ([24.00, 5.25, -6.00], [26.00, 10.25, -4.00]),
    ([-14.00, 0.00, -4.00], [-12.00, 11.00, -2.00]),
    ([28.00, 0.00, -4.00], [30.00, 11.00, -2.00]),
    ([-12.00, 4.75, -4.00], [-10.00, 11.00, -2.00]),
    ([26.00, 4.75, -4.00], [28.00, 11.00, -2.00]),
    ([2.00, 6.25, -4.00], [6.00, 12.50, -2.00]),
    ([10.00, 6.25, -4.00], [14.00, 12.50, -2.00]),
    ([-10.00, 8.00, -4.00], [2.00, 12.50, -2.00]),
    ([6.00, 8.00, -4.00], [10.00, 12.50, -2.00]),
    ([14.00, 8.00, -4.00], [26.00, 12.50, -2.00]),
    ([-12.00, 4.75, -2.00], [-10.00, 10.50, 0.00]),
    ([26.00, 4.75, -2.00], [28.00, 10.50, 0.00]),
    ([2.00, 9.00, -2.00], [6.00, 15.25, 0.00]),
    ([10.00, 9.00, -2.00], [14.00, 15.25, 0.00]),
    ([-10.00, 9.50, -2.00], [-8.00, 15.25, 0.00]),
    ([24.00, 9.50, -2.00], [26.00, 15.25, 0.00]),
    ([-8.00, 10.75, -2.00], [2.00, 15.25, 0.00]),
    ([6.00, 10.75, -2.00], [10.00, 15.25, 0.00]),
    ([14.00, 10.75, -2.00], [24.00, 15.25, 0.00]),
    ([-14.00, 0.00, -2.00], [-12.00, 7.50, 32.00]),
    ([28.00, 0.00, -2.00], [30.00, 7.50, 32.00]),
    ([-10.00, 9.50, 0.00], [-8.00, 18.00, 2.00]),
    ([24.00, 9.50, 0.00], [26.00, 18.00, 2.00]),
    ([2.00, 11.75, 0.00], [6.00, 18.00, 2.00]),
    ([10.00, 11.75, 0.00], [14.00, 18.00, 2.00]),
    ([-4.00, 13.25, 0.00], [2.00, 18.00, 2.00]),
    ([6.00, 13.25, 0.00], [10.00, 18.00, 2.00]),
    ([14.00, 13.25, 0.00], [20.00, 18.00, 2.00]),
    ([-6.00, 13.25, 0.00], [-4.00, 20.50, 2.00]),
    ([20.00, 13.25, 0.00], [22.00, 20.50, 2.00]),
    ([-8.00, 13.25, 0.00], [-6.00, 20.75, 2.00]),
    ([22.00, 13.25, 0.00], [24.00, 20.75, 2.00]),
    ([-12.00, 4.75, 0.00], [-10.00, 15.00, 14.00]),
    ([26.00, 4.75, 0.00], [28.00, 15.00, 14.00]),
    ([-10.00, 9.50, 2.00], [-8.00, 20.75, 4.00]),
    ([24.00, 9.50, 2.00], [26.00, 20.75, 4.00]),
    ([2.00, 14.25, 2.00], [6.00, 20.75, 4.00]),
    ([10.00, 14.25, 2.00], [14.00, 20.75, 4.00]),
    ([-8.00, 14.50, 2.00], [-6.00, 20.75, 4.00]),
    ([22.00, 14.50, 2.00], [24.00, 20.75, 4.00]),
    ([-6.00, 16.00, 2.00], [2.00, 20.75, 4.00]),
    ([6.00, 16.00, 2.00], [10.00, 20.75, 4.00]),
    ([14.00, 16.00, 2.00], [22.00, 20.75, 4.00]),
    ([-10.00, 9.50, 4.00], [-8.00, 21.50, 6.00]),
    ([24.00, 9.50, 4.00], [26.00, 21.50, 6.00]),
    ([-8.00, 14.50, 4.00], [-6.00, 21.50, 6.00]),
    ([22.00, 14.50, 4.00], [24.00, 21.50, 6.00]),
    ([2.00, 17.00, 4.00], [6.00, 23.25, 6.00]),
    ([10.00, 17.00, 4.00], [14.00, 23.25, 6.00]),
    ([-6.00, 18.75, 4.00], [-2.00, 21.50, 6.00]),
    ([18.00, 18.75, 4.00], [22.00, 21.50, 6.00]),
    ([-2.00, 18.75, 4.00], [2.00, 23.25, 6.00]),
    ([6.00, 18.75, 4.00], [10.00, 23.25, 6.00]),
    ([14.00, 18.75, 4.00], [18.00, 23.25, 6.00]),
    ([2.00, 19.75, 6.00], [6.00, 26.00, 8.00]),
    ([10.00, 19.75, 6.00], [14.00, 26.00, 8.00]),
    ([-2.00, 21.50, 6.00], [2.00, 26.00, 8.00]),
    ([6.00, 21.50, 6.00], [10.00, 26.00, 8.00]),
    ([14.00, 21.50, 6.00], [18.00, 26.00, 8.00]),
    ([-8.00, 14.50, 6.00], [-6.00, 20.75, 12.00]),
    ([22.00, 14.50, 6.00], [24.00, 20.75, 12.00]),
    ([-6.00, 19.25, 6.00], [-4.00, 20.50, 12.00]),
    ([20.00, 19.25, 6.00], [22.00, 20.50, 12.00]),
    ([-10.00, 9.50, 6.00], [-8.00, 17.25, 14.00]),
    ([24.00, 9.50, 6.00], [26.00, 17.25, 14.00]),
    ([2.00, 22.50, 8.00], [6.00, 28.75, 10.00]),
    ([10.00, 22.50, 8.00], [14.00, 28.75, 10.00]),
    ([-2.00, 24.00, 8.00], [2.00, 28.75, 10.00]),
    ([6.00, 24.00, 8.00], [10.00, 28.75, 10.00]),
    ([14.00, 24.00, 8.00], [18.00, 28.75, 10.00]),
    ([2.00, 25.00, 10.00], [6.00, 31.00, 12.00]),
    ([10.00, 25.00, 10.00], [14.00, 31.00, 12.00]),
    ([-2.00, 26.75, 10.00], [2.00, 31.00, 12.00]),
    ([6.00, 26.75, 10.00], [10.00, 31.00, 12.00]),
    ([14.00, 26.75, 10.00], [18.00, 31.00, 12.00]),
    ([-8.00, 14.50, 12.00], [-6.00, 22.00, 14.00]),
    ([22.00, 14.50, 12.00], [24.00, 22.00, 14.00]),
    ([-6.00, 19.25, 12.00], [-4.00, 27.00, 14.00]),
    ([20.00, 19.25, 12.00], [22.00, 27.00, 14.00]),
    ([-4.00, 24.00, 12.00], [-2.00, 31.00, 14.00]),
    ([18.00, 24.00, 12.00], [20.00, 31.00, 14.00]),
    ([2.00, 27.75, 12.00], [6.00, 31.00, 14.00]),
    ([10.00, 27.75, 12.00], [14.00, 31.00, 14.00]),
    ([-2.00, 29.00, 12.00], [0.00, 31.00, 14.00]),
    ([16.00, 29.00, 12.00], [18.00, 31.00, 14.00]),
    ([0.00, 29.50, 12.00], [2.00, 31.00, 14.00]),
    ([6.00, 29.50, 12.00], [10.00, 31.00, 14.00]),
    ([14.00, 29.50, 12.00], [16.00, 31.00, 14.00]),
    ([-12.00, 2.00, 14.00], [-10.00, 15.00, 18.00]),
    ([26.00, 2.00, 14.00], [28.00, 15.00, 18.00]),
    ([-10.00, 7.00, 14.00], [-8.00, 17.25, 18.00]),
    ([24.00, 7.00, 14.00], [26.00, 17.25, 18.00]),
    ([-8.00, 11.75, 14.00], [-6.00, 22.00, 18.00]),
    ([22.00, 11.75, 14.00], [24.00, 22.00, 18.00]),
    ([-6.00, 16.50, 14.00], [-4.00, 27.00, 18.00]),
    ([20.00, 16.50, 14.00], [22.00, 27.00, 18.00]),
    ([-4.00, 21.50, 14.00], [-2.00, 31.00, 18.00]),
    ([18.00, 21.50, 14.00], [20.00, 31.00, 18.00]),
    ([-2.00, 26.25, 14.00], [0.00, 30.75, 18.00]),
    ([16.00, 26.25, 14.00], [18.00, 30.75, 18.00]),
    ([-12.00, 4.75, 18.00], [-10.00, 15.00, 26.00]),
    ([26.00, 4.75, 18.00], [28.00, 15.00, 26.00]),
    ([-10.00, 9.50, 18.00], [-8.00, 17.25, 26.00]),
    ([24.00, 9.50, 18.00], [26.00, 17.25, 26.00]),
    ([-8.00, 14.50, 18.00], [-6.00, 22.00, 26.00]),
    ([22.00, 14.50, 18.00], [24.00, 22.00, 26.00]),
    ([-6.00, 19.25, 18.00], [-4.00, 27.00, 26.00]),
    ([20.00, 19.25, 18.00], [22.00, 27.00, 26.00]),
    ([-4.00, 24.00, 18.00], [-2.00, 31.00, 26.00]),
    ([18.00, 24.00, 18.00], [20.00, 31.00, 26.00]),
    ([-2.00, 29.00, 18.00], [0.00, 30.75, 26.00]),
    ([16.00, 29.00, 18.00], [18.00, 30.75, 26.00]),
    ([-12.00, 2.00, 26.00], [-10.00, 15.00, 30.00]),
    ([26.00, 2.00, 26.00], [28.00, 15.00, 30.00]),
    ([-10.00, 7.00, 26.00], [-8.00, 17.25, 30.00]),
    ([24.00, 7.00, 26.00], [26.00, 17.25, 30.00]),
    ([-8.00, 11.75, 26.00], [-6.00, 22.00, 30.00]),
    ([22.00, 11.75, 26.00], [24.00, 22.00, 30.00]),
    ([-6.00, 16.50, 26.00], [-4.00, 27.00, 30.00]),
    ([20.00, 16.50, 26.00], [22.00, 27.00, 30.00]),
    ([-4.00, 21.50, 26.00], [-2.00, 31.00, 30.00]),
    ([18.00, 21.50, 26.00], [20.00, 31.00, 30.00]),
    ([-2.00, 26.25, 26.00], [0.00, 30.75, 30.00]),
    ([16.00, 26.25, 26.00], [18.00, 30.75, 30.00]),
    ([-12.00, 4.75, 30.00], [-10.00, 15.00, 32.00]),
    ([26.00, 4.75, 30.00], [28.00, 15.00, 32.00]),
    ([-10.00, 9.50, 30.00], [-8.00, 17.25, 32.00]),
    ([24.00, 9.50, 30.00], [26.00, 17.25, 32.00]),
    ([-8.00, 14.50, 30.00], [-6.00, 22.00, 32.00]),
    ([22.00, 14.50, 30.00], [24.00, 22.00, 32.00]),
    ([-6.00, 19.25, 30.00], [-4.00, 27.00, 32.00]),
    ([20.00, 19.25, 30.00], [22.00, 27.00, 32.00]),
    ([-4.00, 24.00, 30.00], [-2.00, 31.00, 32.00]),
    ([18.00, 24.00, 30.00], [20.00, 31.00, 32.00]),
    ([-2.00, 29.00, 30.00], [0.00, 30.75, 32.00]),
    ([16.00, 29.00, 30.00], [18.00, 30.75, 32.00]),
];

/// The top of the bed of boughs over its cell's floor, in sixteenths.
const BED: f32 = 1.0;

/// The top of the bed of boughs over its cell's floor, in cells: where a
/// sleeper lies (`lying_place` on the server).
///
/// **Drawn and not collided**: boughs a sixteenth deep are trodden into, and
/// a ledge a sixteenth high is a step, which the collider takes by trying
/// the whole step height over it -- and under a canopy there is not a
/// body's height and half a cell of room. Collided, the bed stopped every
/// player at the mouth (`a_lean_to_keeps_its_sleeper_out_of_the_rain_and_falls_in_at_dawn`).
pub const BED_TOP: f32 = BED * T;

/// How high the canopy's frame is, in cells: the headroom under it.
pub const HEADROOM: f32 = 30.0 * T;

// A body standing on the boughs of the bed fits under the frame: the whole
// point of the canopy ("под навесом можно стоять"), so a number that broke it
// does not build.
const _: () = assert!(BED_TOP + crate::geometry::PLAYER_HEIGHT < HEADROOM);

/// Every box of the whole hut as the model is written, in sixteenths from
/// the anchor cell's corner.
fn written_boxes(mut visit: impl FnMut([f32; 3], [f32; 3])) {
    for (from, to) in BOXES {
        visit(from, to);
    }
}

/// Every box this cell of a hut is walked into as, in cells from the cell's
/// own corner: the hut's boxes cut to the part of it the cell holds, turned
/// the way the hut faces.
pub fn boxes(id: BlockId, mut visit: impl FnMut([f32; 3], [f32; 3])) {
    let Some((across, up, along)) = written_offset(id) else {
        return;
    };
    let quarters = quarters(block_facing(id));
    let (wx, wy, wz) = offset(block_facing(id), (across, up, along));
    // The part of the written hut this cell holds.
    let lo = [across as f32 * 16.0, up as f32 * 16.0, along as f32 * 16.0];
    let hi = [lo[0] + 16.0, lo[1] + 16.0, lo[2] + 16.0];
    written_boxes(|from, to| {
        let from = [from[0].max(lo[0]), from[1].max(lo[1]), from[2].max(lo[2])];
        let to = [to[0].min(hi[0]), to[1].min(hi[1]), to[2].min(hi[2])];
        if (0..3).any(|a| to[a] - from[a] <= 1e-4) {
            return;
        }
        let (ax, az) = turn(quarters, (from[0], from[2]), 8.0);
        let (bx, bz) = turn(quarters, (to[0], to[2]), 8.0);
        let (x0, x1) = (ax.min(bx) * T - wx as f32, ax.max(bx) * T - wx as f32);
        let (z0, z1) = (az.min(bz) * T - wz as f32, az.max(bz) * T - wz as f32);
        visit([x0, from[1] * T - wy as f32, z0], [x1, to[1] * T - wy as f32, z1]);
    });
}

/// The box round every box of this cell, in cells from its corner: what a
/// ray stops at, what a placement beside a body asks, and -- its top -- how
/// tall the cell is to anything resting on it. `None` for no hut.
pub fn extent(id: BlockId) -> Option<([f32; 3], [f32; 3])> {
    let mut found: Option<([f32; 3], [f32; 3])> = None;
    boxes(id, |from, to| {
        found = Some(match found {
            None => (from, to),
            Some((lo, hi)) => (
                [lo[0].min(from[0]), lo[1].min(from[1]), lo[2].min(from[2])],
                [hi[0].max(to[0]), hi[1].max(to[1]), hi[2].max(to[2])],
            ),
        });
    });
    found
}

#[cfg(test)]
#[path = "lean_to_tests.rs"]
mod tests;
