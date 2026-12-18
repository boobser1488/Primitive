//! **The column, cut into sixteen-block sections for drawing.**
//!
//! A chunk is a column the whole height of the world, 16 x 384 x 16, and
//! it stays one: one mesh, one allocation in the arena, one entry in every
//! map. What this module adds is the *vertical* half of the question "what
//! can the camera see" -- which sections of which columns are reachable by
//! sight from the section the eye is in -- and a way for the renderer to
//! leave the rest of a column's triangles out without the column being
//! split.
//!
//! **Why it pays.** `mesh::section_probe` meshed real terrain and found
//! 38 to 60 per cent of the solid triangles lying wholly under the lowest
//! ground near them: cave walls, ore pockets, the inside of every hollow
//! the generator carved. A player standing on a meadow can see none of it
//! except down a cave mouth, and every one of those triangles was fetched,
//! transformed and rasterised -- front-facing, so the rasteriser could not
//! drop them as it drops back faces, only the depth test after it.
//!
//! **How it decides**, the way the cave culling of a well-known block game
//! does (Tommaso Checchi's): each section records which of its six faces
//! are joined to which by cells sight passes through (`connectivity`, on
//! the mesh worker). A breadth-first walk from the eye's section crosses
//! from section to section only through a face its connectivity joins to
//! the face it came in by, and never in the direction opposite one it has
//! already gone -- sight runs in straight lines, so a path that went east
//! and then west is not a line of sight to anything. Whatever the walk
//! reaches may be visible; the rest certainly is not.
//!
//! **How the renderer uses it without splitting a mesh.** Inside each of
//! a mesh's six direction groups the triangles are sorted by the lowest
//! section they could be seen from (`sort_group`). The sections a column
//! shows are then a range `lo..=hi`, and the triangles to draw are one
//! contiguous run of each group -- so the number of sub-draws does not
//! change at all, and a phone that loops its draws pays nothing per
//! section. `SectionIndex::window` is that run.
//!
//! Rejected, and written down because each is the obvious next idea:
//!
//! * **A mesh per section** (24 meshes a column, rebuilt one at a time).
//!   It is what "vertical chunks" usually means, and it buys the one thing
//!   this does not: an edit re-meshes sixteen blocks of height instead of
//!   the column. Measured, that is not worth buying -- a whole column
//!   meshes in 0.4 ms on a worker (`[F3]` mesh_time/s over meshed/s at a
//!   render distance of 24), less than a frame, while the price is
//!   twenty-four times the arena blocks, the draws and the map entries,
//!   and a seam -- with its T-junctions and its light -- every sixteen
//!   blocks of height that the coarse bands would have to close again.
//! * **Cutting by sky light** (draw nothing under the lowest lit cell).
//!   Cheap, and wrong: light dies in fifteen blocks along a tunnel and
//!   sight does not, so a cave seen straight down its mouth would vanish
//!   from its sixteenth block on.
//! * **Cutting by height under the player** (draw nothing more than N
//!   blocks below the eye while it is above ground). Wrong at every cliff
//!   and every ravine, which are exactly the places a player stands at the
//!   edge of and looks down.
//! * **Storage and the protocol by section.** Already so where it matters:
//!   `PackedChunk` keeps a palette per section and a uniform section is
//!   one word, and a save holds only the edits (`edits.bin`), not the
//!   blocks. Nothing on the wire or the disk had to change, which is also
//!   why every old world loads.
//! * **Streaming by the player's height** (no meshes for the deep
//!   sections while the player is on the surface). The mesh is a column,
//!   so leaving its deep part out means meshing it again the moment the
//!   player goes down a cave -- a wait at the mouth of every cave for
//!   triangles that, kept, cost only arena space: the walk already keeps
//!   them off the GPU's pipeline. Not measured as worth it: the arena
//!   held 424 MB with or without the cull, and the frame does not wait
//!   on memory.
//!
//! **What it measured** (render distance 24, the `night` world standing
//! at spawn, 1920x1080, a GTX 1050 Ti, the old binary and the new one
//! run in turn): the solid pass 4.27 ms to 3.58, its triangles 1846
//! thousand to 1542 thousand, the GPU's frame less the shadow stage --
//! which comes and goes between runs on its own -- 9.6-9.9 ms to 9.1,
//! and 78 fps to 81 with the shadow drawn, 90 to 93-95 without. The
//! mesher pays for the joins inside its noise (0.38-0.44 ms a column
//! either way), the GPU's memory does not change, and the walk costs the
//! main thread 1.5-1.9 ms each time it runs, which at this distance is
//! about fifty times in a forty-second run, nearly all of them while the
//! world streams in.
//!
//! **Not measured, and labelled so**: a phone. A device whose driver has
//! no multi-draw loops over the sub-draws (`renderer`'s solid pass), and
//! a group cut to a window no longer joins the group beside it into one
//! draw, so there it may cost a few hundred calls a frame for what it
//! saves in vertices. So the cull is on by default only where the terrain
//! is one multi-draw, and off on such a device until it is measured there
//! (a game's frame-cost switch, `OPT_SECTION_CULL=1` under its prefix,
//! is what asks the question on the device).

use bad_engine_core::packed::{SECTIONS, SECTION_HEIGHT};

/// Which pairs of a section's six faces are joined by cells sight passes
/// through, one bit a pair, `pair_bit` numbering them. Faces are numbered
/// as `mesh::FACE_OUTWARD`: +Y, -Y, +X, -X, +Z, -Z, so a face's opposite
/// is `face ^ 1`.
pub type Joins = u16;

/// Every face joined to every other: a section of air.
pub const ALL_JOINED: Joins = (1 << 15) - 1;

/// The bit for faces `a` and `b`, either way round. Fifteen pairs of six
/// faces, numbered row by row of the upper triangle.
#[inline]
pub fn pair_bit(a: usize, b: usize) -> Joins {
    let (a, b) = if a < b { (a, b) } else { (b, a) };
    debug_assert!(a != b && b < 6);
    // Row a starts after the rows above it: 5 + 4 + ... pairs.
    let row_start = a * (11 - a) / 2;
    1 << (row_start + (b - a - 1))
}

/// Which faces of each section are joined to which, given whether a cell
/// of the column stops sight. `blocks_sight(x, y, z)` is asked in chunk
/// coordinates; `ceiling` is one past the highest cell holding anything,
/// and every section from there up is air without asking.
///
/// Sections that are all one or the other are answered without the flood:
/// solid rock joins nothing, air joins everything. Only a section holding
/// both is filled, from each open cell not yet reached, collecting the
/// faces of the section that region touches.
pub fn connectivity(blocks_sight: impl Fn(usize, usize, usize) -> bool, ceiling: i32) -> [Joins; SECTIONS] {
    const SIDE: usize = 16;
    const CELLS: usize = SIDE * SIDE * SECTION_HEIGHT;
    debug_assert_eq!(SECTION_HEIGHT, SIDE);
    let mut joins = [ALL_JOINED; SECTIONS];
    // One bit a cell: set for a cell that stops sight or has been reached.
    let mut closed = [0u64; CELLS / 64];
    let mut stack: Vec<u16> = Vec::with_capacity(CELLS);
    let at = |x: usize, y: usize, z: usize| (y * SIDE + z) * SIDE + x;
    for (section, joined) in joins.iter_mut().enumerate() {
        let base = section * SECTION_HEIGHT;
        if base as i32 >= ceiling {
            break; // sky from here up: ALL_JOINED, as initialised
        }
        closed.fill(0);
        let mut solid = 0usize;
        for y in 0..SECTION_HEIGHT {
            for z in 0..SIDE {
                for x in 0..SIDE {
                    if blocks_sight(x, base + y, z) {
                        let cell = at(x, y, z);
                        closed[cell / 64] |= 1 << (cell % 64);
                        solid += 1;
                    }
                }
            }
        }
        if solid == 0 {
            continue;
        }
        if solid == CELLS {
            *joined = 0;
            continue;
        }
        let mut result: Joins = 0;
        for start in 0..CELLS {
            if closed[start / 64] & (1 << (start % 64)) != 0 {
                continue;
            }
            closed[start / 64] |= 1 << (start % 64);
            stack.push(start as u16);
            let mut touched = 0u8;
            while let Some(cell) = stack.pop() {
                let cell = cell as usize;
                let (x, z, y) = (cell % SIDE, (cell / SIDE) % SIDE, cell / (SIDE * SIDE));
                // Faces in `FACE_OUTWARD` order: +Y, -Y, +X, -X, +Z, -Z.
                let steps: [(bool, usize, isize); 6] = [
                    (y == SECTION_HEIGHT - 1, 0, (SIDE * SIDE) as isize),
                    (y == 0, 1, -((SIDE * SIDE) as isize)),
                    (x == SIDE - 1, 2, 1),
                    (x == 0, 3, -1),
                    (z == SIDE - 1, 4, SIDE as isize),
                    (z == 0, 5, -(SIDE as isize)),
                ];
                for (edge, face, step) in steps {
                    if edge {
                        touched |= 1 << face;
                        continue;
                    }
                    let next = (cell as isize + step) as usize;
                    if closed[next / 64] & (1 << (next % 64)) == 0 {
                        closed[next / 64] |= 1 << (next % 64);
                        stack.push(next as u16);
                    }
                }
            }
            for a in 0..6 {
                for b in a + 1..6 {
                    if touched & (1 << a) != 0 && touched & (1 << b) != 0 {
                        result |= pair_bit(a, b);
                    }
                }
            }
            if result == ALL_JOINED {
                break;
            }
        }
        *joined = result;
    }
    joins
}

/// Where a mesh's cube faces sit by section, so a column can be drawn
/// from `lo` to `hi` and no further: built on the worker beside the mesh
/// (`mesh::build_mesh`), read by the renderer every frame.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionIndex {
    /// For each of the six direction groups, where in the index buffer
    /// its triangles seen from section `k` and above begin; entry
    /// `SECTIONS` is the group's end.
    pub starts: [[u32; SECTIONS + 1]; 6],
    /// For each group and section `k`, the lowest section any triangle
    /// reaching up to `k` starts in -- a wall a section and a half tall
    /// is sorted by its foot, and still has to be drawn when only its
    /// head is in sight.
    pub reach: [[u8; SECTIONS]; 6],
    /// Which faces of each section sight crosses between. See
    /// `connectivity`.
    pub joins: [Joins; SECTIONS],
}

impl Default for SectionIndex {
    /// Nothing filed and everything open: an empty mesh draws nothing
    /// either way, and a column nobody has looked inside must not stop
    /// the walk.
    fn default() -> Self {
        Self {
            starts: [[0; SECTIONS + 1]; 6],
            reach: [std::array::from_fn(|k| k as u8); 6],
            joins: [ALL_JOINED; SECTIONS],
        }
    }
}

impl SectionIndex {
    /// The run of each direction group that a column showing sections
    /// `lo..=hi` has to draw, as absolute positions in its index buffer.
    pub fn window(&self, lo: u8, hi: u8) -> [(u32, u32); 6] {
        let (lo, hi) = (lo as usize, (hi as usize).min(SECTIONS - 1));
        std::array::from_fn(|face| {
            let from = self.starts[face][self.reach[face][lo] as usize];
            let to = self.starts[face][hi + 1];
            (from, to.max(from))
        })
    }
}

/// The lowest and highest section a triangle could be seen from.
///
/// From the cell its face looks into, which for a floor at the plane
/// `y = 16k` is the section above the plane and for a ceiling there the
/// one below: so the band reaches a block under the lowest corner and up
/// to the highest, and a face on a section's boundary is filed with both.
#[inline]
fn band(low: f32, high: f32) -> (usize, usize) {
    let section = |y: f32| ((y.floor().max(0.0) as usize) / SECTION_HEIGHT).min(SECTIONS - 1);
    (section(low - 1.0), section(high))
}

/// Sorts one direction group's triangles by the lowest section they can
/// be seen from, and files where each section's run starts.
///
/// `group` is the group's indices, three to a triangle; `first` is where
/// the group will begin in the mesh's index buffer. A counting sort, so a
/// group costs two passes and one scratch vector, not a comparison sort.
pub fn sort_group(
    group: &mut Vec<u32>,
    scratch: &mut Vec<u32>,
    height_of: impl Fn(u32) -> f32,
    first: u32,
    starts: &mut [u32; SECTIONS + 1],
    reach: &mut [u8; SECTIONS],
) {
    let mut counts = [0u32; SECTIONS];
    // The lowest foot among triangles whose head is at each section.
    let mut foot_for_head = [u8::MAX; SECTIONS];
    let bands: Vec<(u8, u8)> = group
        .chunks_exact(3)
        .map(|tri| {
            let (mut low, mut high) = (f32::MAX, f32::MIN);
            for &index in tri {
                let y = height_of(index);
                low = low.min(y);
                high = high.max(y);
            }
            let (foot, head) = band(low, high);
            counts[foot] += 1;
            foot_for_head[head] = foot_for_head[head].min(foot as u8);
            (foot as u8, head as u8)
        })
        .collect();
    let mut at = [0u32; SECTIONS];
    let mut running = 0u32;
    for k in 0..SECTIONS {
        at[k] = running;
        starts[k] = first + running * 3;
        running += counts[k];
    }
    starts[SECTIONS] = first + running * 3;
    let mut lowest = u8::MAX;
    for k in (0..SECTIONS).rev() {
        lowest = lowest.min(foot_for_head[k]);
        reach[k] = lowest.min(k as u8);
    }
    scratch.clear();
    scratch.resize(group.len() - group.len() % 3, 0);
    for (tri, &(foot, _)) in group.chunks_exact(3).zip(&bands) {
        let slot = at[foot as usize] as usize * 3;
        scratch[slot..slot + 3].copy_from_slice(tri);
        at[foot as usize] += 1;
    }
    group.truncate(scratch.len());
    group.copy_from_slice(scratch);
}

/// What the walk decided about one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// The walk has not seen this column's mesh yet -- it landed after
    /// the walk ran. Drawn whole: a column must never vanish for a frame
    /// because it is new.
    Whole,
    /// Nothing in it is reachable by sight.
    Hidden,
    /// Sections `lo..=hi` are, and the rest are not.
    Sections(u8, u8),
}

/// The breadth-first walk over sections, and the answer it last gave.
///
/// Run when the eye moves into another section or the meshes it walked
/// over change, never per frame for its own sake: the answer depends on
/// nothing else (the frustum is deliberately not part of it, so turning
/// the head costs nothing here -- the frustum still culls whole columns
/// after it, with each column's box cut to its `lo..=hi`).
#[derive(Default)]
pub struct Walk {
    /// Scratch, kept so a walk allocates nothing once warm.
    joins: Vec<Joins>,
    /// Which sections of each column the walk reached, a bit each.
    seen: Vec<u32>,
    /// By which faces each section has been entered, a bit each.
    ///
    /// **A section is walked once per face it is entered by, not once.**
    /// Walked once, the first way in decides what the section leads to:
    /// a hillside section reached first through its top -- turf, no way
    /// down -- was closed, and the cave mouth in its west face, reached a
    /// step later by the straight line from the eye, found the section
    /// already done and the cave behind it was never drawn. That is the
    /// known blind spot of the walk this copies; six bits a section close
    /// it for the price of walking a section more than once.
    ///
    /// **Except a section of open air, which is walked once.** Its joins
    /// do not depend on the face it was entered by -- every face reaches
    /// every other -- and the one exit the entry face forbids, straight
    /// back, the rule against reversing forbids already. A second entry
    /// differs from the first only in the directions its line has gone,
    /// and there the first line in wins, as it does in the walk this
    /// copies -- the blind spot above is about joins, which air does not
    /// have. Walking air again was most of the walk: the sky over the ground is nearly
    /// every section the walk visits, and it was being entered from up to
    /// six sides each. Measured at a render distance of 24 on the `night`
    /// world, 2.5 ms a walk before this.
    entered: Vec<u8>,
    queue: std::collections::VecDeque<(u32, u8, u8, u8)>,
}

impl Walk {
    /// Walks from the section the eye is in and returns, for each column
    /// in `columns`, what of it is shown.
    ///
    /// `eye` is the eye's chunk and height in blocks; `columns` yields
    /// each meshed column's offset from the eye's chunk, its joins and the
    /// height of its highest vertex. Columns outside the square `radius`
    /// chunks round the eye are not walked through and come back `Whole`.
    /// A column with no mesh is walked through as air, so a hole in what
    /// is loaded never hides what is behind it.
    ///
    /// **The walk stops one section over the highest thing drawn**, or at
    /// the eye if that is higher. Above it every column is empty air, and
    /// a line of sight that has gone up can never come down again (the
    /// rule against reversing), so nothing up there leads anywhere the
    /// layer under it does not. Measured at a render distance of 24 over
    /// the `night` world, whose ground stays under the sixth section of
    /// twenty-four, the whole height took 6.2 ms a walk on the main thread
    /// -- most of it spent going round and round an empty sky.
    pub fn run<'a>(
        &mut self,
        eye_height: f32,
        radius: i32,
        columns: impl Iterator<Item = ((i32, i32), &'a [Joins; SECTIONS], f32)> + Clone,
    ) -> impl Fn((i32, i32)) -> Shown + '_ {
        let side = (2 * radius + 1) as usize;
        let columns_total = side * side;
        self.joins.clear();
        self.joins.resize(columns_total * SECTIONS, ALL_JOINED);
        self.seen.clear();
        self.seen.resize(columns_total, 0);
        self.entered.clear();
        self.entered.resize(columns_total * SECTIONS, 0);
        self.queue.clear();
        let slot = move |(dx, dz): (i32, i32)| -> Option<usize> {
            (dx.abs() <= radius && dz.abs() <= radius)
                .then(|| ((dz + radius) as usize) * side + (dx + radius) as usize)
        };
        let mut highest = 0i32;
        for (offset, joins, top) in columns {
            if let Some(column) = slot(offset) {
                self.joins[column * SECTIONS..(column + 1) * SECTIONS].copy_from_slice(joins);
                if top >= 0.0 {
                    highest = highest.max(top as i32 / SECTION_HEIGHT as i32);
                }
            }
        }
        // An eye above or below the world sees every column whole from
        // there: the walk is for an eye among the sections.
        let start_section = eye_height.floor() as i32 / SECTION_HEIGHT as i32;
        let ceiling = (highest + 1).max(start_section).min(SECTIONS as i32 - 1);
        let everything = !(0..SECTIONS as i32).contains(&start_section) || eye_height < 0.0;
        if !everything {
            let start = slot((0, 0)).expect("the eye's own column is inside any radius");
            self.seen[start] |= 1 << start_section;
            // 6 means "came in by no face": every face of the eye's own
            // section is open to it.
            self.queue.push_back((start as u32, start_section as u8, 6, 0));
        }
        // (dx, dy, dz) a face steps by, in `FACE_OUTWARD` order.
        const STEP: [(i32, i32, i32); 6] = [(0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)];
        while let Some((column, section, came_in, went)) = self.queue.pop_front() {
            let column = column as usize;
            let joins = self.joins[column * SECTIONS + section as usize];
            let (cx, cz) = ((column % side) as i32 - radius, (column / side) as i32 - radius);
            for (face, &(dx, dy, dz)) in STEP.iter().enumerate() {
                // Never back toward where sight came from: a line that
                // went east does not then go west.
                if went & (1 << (face ^ 1)) != 0 {
                    continue;
                }
                if came_in != 6 && (came_in as usize == face || joins & pair_bit(came_in as usize, face) == 0) {
                    continue;
                }
                let next_section = section as i32 + dy;
                if !(0..=ceiling).contains(&next_section) {
                    continue;
                }
                let Some(next) = slot((cx + dx, cz + dz)) else {
                    continue;
                };
                let entry = next * SECTIONS + next_section as usize;
                if self.entered[entry] & (1 << (face ^ 1)) != 0 {
                    continue;
                }
                self.entered[entry] |= if self.joins[entry] == ALL_JOINED { 0x3f } else { 1 << (face ^ 1) };
                self.seen[next] |= 1 << next_section;
                self.queue
                    .push_back((next as u32, next_section as u8, (face ^ 1) as u8, went | (1 << face)));
            }
        }
        let seen = &self.seen;
        move |offset| {
            if everything {
                return Shown::Whole;
            }
            let Some(column) = slot(offset) else {
                return Shown::Whole;
            };
            let bits = seen[column];
            if bits == 0 {
                Shown::Hidden
            } else {
                Shown::Sections(bits.trailing_zeros() as u8, (31 - bits.leading_zeros()) as u8)
            }
        }
    }
}

#[cfg(test)]
#[path = "sections_tests.rs"]
mod tests;
