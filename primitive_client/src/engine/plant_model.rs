//! **The plants that are not a cross**: a fern's fronds and a bine hanging
//! down. What shape each plant takes is `primitive_shared::plant_form`; this
//! is the drawing of it.
//!
//! ## Where a shape stands
//!
//! **Inside the box the plant is aimed at**, always: `plant_spot::Spot`
//! already gives every plant a middle, a turn, a reach and a height, and the
//! crosshair and the cracks stop at `Spot::bounds`. Every corner written here
//! is held to that box (`every_shape_stays_inside_the_box_it_is_aimed_at`),
//! so a fern that spreads its fronds is still pulled up by clicking on a
//! frond, and never from the empty grass beside it.
//!
//! ## What a shape is painted with
//!
//! * A **frond** is a rib with a leaflet hanging off each side, each
//!   leaflet one half of the frond picture either side of its midrib, the
//!   way a palm's crown is drawn (`mesh::frond_block`).
//! * A **bine** is strips of a picture drawn for it, the whole width of the
//!   picture across the strip, its length along it.
//! * A **bracken's stalk**, carried up its top cell to where the fronds
//!   leave it, is a box one texel across in one colour: the frond picture's
//!   own midrib, which is what a bracken's stalk runs on into.
//!
//! ## Near and far
//!
//! A shape costs ten to forty times the four triangles of a cross. **They are
//! drawn inside the stones' full-detail line** (`lod::stones_at`, four chunks
//! by default) **and the cross is drawn past it**: from sixty blocks off a
//! fern is a green smudge either way, and the cross is the smudge the game
//! drew for years. See `Neighbourhood::draw_plant_shapes`.
//!
//! ## Rejected
//!
//! * **Bending the cross's quads into a fern.** A frond is a strip that leaves
//!   the crown and comes back down; two pictures cannot arch.
//! * **A fern's frond as one bent strip**, the whole picture across it --
//!   the first drawing of it, a wisp of pale stalks from a step off. See
//!   [`fern`].
//! * **Flowers as boxes on stalks and shrubs as heaps of small cubes**, which
//!   this file drew for a night ("сделай меньше 3д моделей для растений").
//!   See `plant_form`'s note for why they went back to the cross; with them
//!   went the colours read off each plant's picture to paint the boxes, and
//!   five foliage pictures nothing else wore.
//! * **A wind for the boxes.** The sway lives in the coordinate word's spare
//!   bits, and a fine coordinate has none spare (`Vertex::swaying`); a bine is
//!   drawn with whole pictures for exactly that reason, and sways.

use glam::Vec3;
use primitive_shared::plant_form::{Fern, Form};
use primitive_shared::plant_spot::{spot, Spot};
use primitive_shared::types::BlockId;

use crate::engine::mesh::{cell_hash, face_uv, pack_light, Vertex};

/// Which pictures a shaped plant is drawn with, from the atlas.
#[derive(Debug, Clone, Copy)]
pub struct Art {
    /// What the shape itself wears: the frond, the bine.
    pub shape: u32,
    /// The bine's last cell, which ends in a tip rather than running on.
    pub tip: u32,
    /// The climate's tint, for a plant that takes it.
    pub tint: u32,
}

/// One flat piece of a shape: four corners in the cell's units and where in
/// the picture each wears.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    pub corners: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    /// For a bine: whole-picture coordinates, which can sway.
    pub whole: bool,
    /// The tip's picture rather than the shape's.
    pub tip: bool,
}

/// One box of a shape, in sixteenths of the cell, already on the texel grid:
/// a bracken's stalk, painted the frond's midrib ([`MIDRIB`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cube {
    pub from: [f32; 3],
    pub to: [f32; 3],
}

/// The texel a stalk is painted with: the frond picture's midrib at its
/// foot, the middle columns of its bottom row (`plants/fern_frond.png`).
pub const MIDRIB: [f32; 2] = [7.5 / 16.0, 15.5 / 16.0];

/// A shape, before it is turned into vertices: what a test can read without
/// an atlas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shape {
    pub strips: Vec<Strip>,
    pub cubes: Vec<Cube>,
}

/// What the cell below and above a plant hold, for a bine: whether the rope
/// goes on through its floor, and how many cells of it hang over this one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hanging {
    pub continues_below: bool,
    pub cells_above: u8,
}

/// A small hash of a plant, for how many fronds and where each cube sits.
fn noise(cell: [i32; 3], salt: u32) -> u32 {
    cell_hash(cell[0] ^ salt as i32, cell[1], cell[2].wrapping_add(salt as i32))
}

fn unit(word: u32, shift: u32) -> f32 {
    ((word >> shift) & 0xFF) as f32 / 255.0
}

/// A box in sixteenths, kept inside the plant's box and laid on the texel
/// grid: whole sixteenths, at least one across.
fn cube_in(spot: &Spot, centre: [f32; 2], foot: f32, size: [f32; 3]) -> Cube {
    let (lo, hi) = spot.bounds();
    let mut from = [0.0; 3];
    let mut to = [0.0; 3];
    for (axis, c) in [(0usize, centre[0]), (2usize, centre[1])] {
        let half = size[axis] * 0.5;
        let low = (lo[axis] * 16.0).ceil();
        let high = (hi[axis] * 16.0).floor();
        let a = ((c * 16.0) - half).round().clamp(low, (high - 1.0).max(low));
        let b = (a + size[axis].max(1.0)).min(high.max(a + 1.0));
        from[axis] = a;
        to[axis] = b;
    }
    let ceiling = (hi[1] * 16.0).floor().max(1.0);
    let a = (foot * 16.0).round().clamp(0.0, ceiling - 1.0);
    from[1] = a;
    to[1] = (a + size[1].max(1.0)).min(ceiling);
    Cube { from, to }
}

/// **A fern, drawn the way a palm's crown is** (`mesh::frond_block`): each
/// frond a rib along an arch out of the crown, and a leaflet hanging down off
/// it on each side, the two halves of the frond picture either side of its
/// midrib. A bracken's top is the same fronds held out flat off the top of
/// its stalk.
///
/// **It was a bent strip a frond**, the whole picture across a strip three
/// pieces long that rose, arched and drooped -- "убери сложные модели
/// папоротника, сделай как листья пальмы". Seen from a step off, a strip a
/// sixth of a block wide edge-on to the eye was a pale stalk, and six of
/// them round a crown read as a wisp of dry grass rather than a fern. A rib
/// with a leaflet hanging off each side is never edge-on from everywhere at
/// once: the pair is a shallow roof, and a roof shows its face from above
/// and from the side alike, which is why the palm was drawn that way.
///
/// **And a bracken's fronds floated a block over its stalk.** They were the
/// strip with a `lift` of nearly half the cell under its foot and nothing
/// drawn there: the stalk below ends at its cell's ceiling, and the fronds
/// began half a cell above that, in the air. The stalk now goes on up the
/// top cell to where the fronds leave it ([`MIDRIB`]).
///
/// Three pieces along a frond, one leaflet a side: the arch needs three to
/// read as a curve, and the palm's second, hanging rank is what a frond the
/// size of a man needs from under it -- a fern is looked down on.
pub fn fern(cell: [i32; 3], block: BlockId, look: Fern) -> Shape {
    let spot = spot(cell, block);
    let (lo, hi) = spot.bounds();
    let word = noise(cell, 0xF3A1);
    let count = look.fronds as u32 + (word % 3);
    let reach = spot.reach();
    let h = spot.height;
    const PIECES: usize = 3;
    let mut strips = Vec::with_capacity(count as usize * PIECES * 2);
    let mut cubes = Vec::new();
    // Where the fronds leave the plant: the crown on the ground for a fern,
    // the top of its stalk for a bracken.
    let foot = look.lift * h;
    if foot > 1.0 / 16.0 {
        cubes.push(cube_in(&spot, spot.middle, 0.0, [1.0, foot * 16.0, 1.0]));
    }
    let held = |p: Vec3| -> [f32; 3] { [p.x.clamp(lo[0], hi[0]), p.y.clamp(lo[1], hi[1]), p.z.clamp(lo[2], hi[2])] };
    for i in 0..count {
        let jitter = (unit(word, 8 + (i % 3) * 8) - 0.5) * 0.5;
        let angle = spot.turn + i as f32 * std::f32::consts::TAU / count as f32 + jitter;
        let (sin, cos) = angle.sin_cos();
        // The furthest a frond can run before its tip leaves the box: the
        // box is square, so a frond toward its corner may run further than
        // one toward its side.
        let length = reach / cos.abs().max(sin.abs()) * (0.85 + 0.15 * unit(word, (i % 4) * 8));
        // How high the arch stands over where the frond leaves: a fern's
        // rises out of the crown and falls back to a third of it at the tip,
        // a bracken's is held out nearly level.
        let rise = look.rise * (h - foot) * (0.85 + 0.3 * unit(word, 4 + (i % 3) * 8));
        let rib = |s: f32| -> Vec3 {
            let y = foot + rise * (3.2 * s - 2.9 * s * s) + 0.02;
            Vec3::new(spot.middle[0] + cos * length * s, y, spot.middle[1] + sin * length * s)
        };
        // Half a frond's width: narrow out of the crown, widest a third of
        // the way along, a point at the tip -- the frond picture's outline.
        let half_width = |s: f32| (0.05 + 0.2 * (std::f32::consts::PI * (0.15 + 0.85 * s)).sin()) * h.max(0.6);
        let across = Vec3::new(-sin, 0.0, cos);
        // The leaflet's outer edge hangs below the rib, more toward the tip,
        // as a frond's does: flat, the pair is a plank seen edge-on.
        let edge = |s: f32, side: f32| -> Vec3 {
            let w = half_width(s);
            rib(s) + across * (w * side) - Vec3::new(0.0, w * (0.35 + 0.45 * s), 0.0)
        };
        for piece in 0..PIECES {
            let (a, b) = (piece as f32 / PIECES as f32, (piece + 1) as f32 / PIECES as f32);
            // Along the frond is up the picture, its foot at the bottom row;
            // across, the midrib is the picture's middle column and each
            // side wears its own half.
            let (va, vb) = (1.0 - a, 1.0 - b);
            for (side, u) in [(-1.0, 0.0), (1.0, 1.0)] {
                strips.push(Strip {
                    corners: [held(rib(a)), held(rib(b)), held(edge(b, side)), held(edge(a, side))],
                    uv: [[0.5, va], [0.5, vb], [u, vb], [u, va]],
                    whole: false,
                    tip: false,
                });
            }
        }
    }
    Shape { strips, cubes }
}

/// **A bine**: three strands hanging the height of the cell, each on its own
/// line through the cell and turned its own way, carried on into the cell
/// below; where nothing hangs below, the strand wears the tip.
pub fn vine(cell: [i32; 3], block: BlockId, hanging: Hanging) -> Shape {
    let spot = spot(cell, block);
    let (lo, hi) = spot.bounds();
    // From the column, as the spot is: the strands of one bine are the same
    // strands in every cell of it.
    let word = cell_hash(cell[0], 0x0B1E, cell[2]);
    let mut strips = Vec::with_capacity(3);
    for s in 0..3u32 {
        let bits = cell_hash(s as i32, word as i32, 0x41E);
        let angle = unit(bits, 0) * std::f32::consts::PI;
        let (sin, cos) = angle.sin_cos();
        let half = 0.13;
        let reach = spot.reach();
        let c = [
            spot.middle[0] + (unit(bits, 8) - 0.5) * reach,
            spot.middle[1] + (unit(bits, 16) - 0.5) * reach,
        ];
        let held = |x: f32, z: f32| [x.clamp(lo[0], hi[0]), z.clamp(lo[2], hi[2])];
        let a = held(c[0] - cos * half, c[1] - sin * half);
        let b = held(c[0] + cos * half, c[1] + sin * half);
        strips.push(Strip {
            corners: [[a[0], 0.0, a[1]], [b[0], 0.0, b[1]], [b[0], 1.0, b[1]], [a[0], 1.0, a[1]]],
            uv: [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
            whole: true,
            tip: !hanging.continues_below,
        });
    }
    Shape { strips, cubes: Vec::new() }
}

/// The shape of a plant of this form, or `None` for a cross.
pub fn shape(cell: [i32; 3], block: BlockId, form: Form, hanging: Hanging) -> Option<Shape> {
    match form {
        Form::Cross => None,
        Form::Fern(look) => Some(fern(cell, block, look)),
        Form::Vine => Some(vine(cell, block, hanging)),
    }
}

/// The six faces of a box in the mesher's order and winding -- the table
/// `mesh::push_box_moved` writes, for a box that is not on its grid of
/// turns.
fn box_faces(lo: [f32; 3], hi: [f32; 3]) -> [(usize, [[f32; 3]; 4]); 6] {
    [
        (0, [[lo[0], hi[1], hi[2]], [hi[0], hi[1], hi[2]], [hi[0], hi[1], lo[2]], [lo[0], hi[1], lo[2]]]),
        (1, [[lo[0], lo[1], lo[2]], [hi[0], lo[1], lo[2]], [hi[0], lo[1], hi[2]], [lo[0], lo[1], hi[2]]]),
        (2, [[hi[0], lo[1], hi[2]], [hi[0], lo[1], lo[2]], [hi[0], hi[1], lo[2]], [hi[0], hi[1], hi[2]]]),
        (3, [[lo[0], lo[1], lo[2]], [lo[0], lo[1], hi[2]], [lo[0], hi[1], hi[2]], [lo[0], hi[1], lo[2]]]),
        (4, [[lo[0], lo[1], hi[2]], [hi[0], lo[1], hi[2]], [hi[0], hi[1], hi[2]], [lo[0], hi[1], hi[2]]]),
        (5, [[hi[0], lo[1], lo[2]], [lo[0], lo[1], lo[2]], [lo[0], hi[1], lo[2]], [hi[0], hi[1], lo[2]]]),
    ]
}

/// A shape into the cut-out pass: the strips lit as a plant is (as an upward
/// face, the same from every side), a stalk's box lit by the faces it is.
///
/// `at` is the cell's corner in the chunk, already dropped onto the real top
/// of the ground (`types::stand_drop`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit(
    shape: &Shape,
    at: [f32; 3],
    art: &Art,
    light: u8,
    sway: Option<crate::engine::mesh::Root>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    let up = pack_light(sky, block_light, 3, 0);
    for strip in &shape.strips {
        let base = vertices.len() as u32;
        let layer = if strip.tip { art.tip } else { art.shape };
        for (corner, uv) in strip.corners.into_iter().zip(strip.uv) {
            let position = [at[0] + corner[0], at[1] + corner[1], at[2] + corner[2]];
            let vertex = if strip.whole {
                let reach = sway.map_or(0, |root| crate::engine::sway::reach_bits(root.reach(corner[1])));
                Vertex::tinted(position, uv, layer, up, art.tint).swaying(reach)
            } else {
                Vertex::tinted(position, [0.0, 0.0], layer, up, art.tint).with_fine_uv(uv)
            };
            vertices.push(vertex);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    const T: f32 = 1.0 / 16.0;
    for cube in &shape.cubes {
        // Grown by a hair, for `mesh::BITE`'s reason, as every box is.
        let bite = crate::engine::mesh::BITE;
        let lo = cube.from.map(|c| (c - bite) * T);
        let hi = cube.to.map(|c| (c + bite) * T);
        for (face, corners) in box_faces(lo, hi) {
            // The bottom of a cube standing on the ground is never seen.
            if face == 1 && cube.from[1] <= 0.0 {
                continue;
            }
            let packed = pack_light(sky, block_light, 3, face as u8);
            let base = vertices.len() as u32;
            for corner in corners {
                vertices.push(
                    Vertex::tinted([at[0] + corner[0], at[1] + corner[1], at[2] + corner[2]], [0.0, 0.0], art.shape, packed, art.tint)
                        .with_fine_uv(MIDRIB),
                );
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

/// **A pot of earth**, in boxes of clay a sixteenth on the grid: a narrow
/// foot, a belly, a neck and a rim a sixteenth thick round the earth, which
/// stands at `types::POT_EARTH` -- where the plant in it is drawn standing
/// (`types::stand_drop`).
///
/// A whole cell tall, the height the row collides at, so nothing in the
/// world moves; and narrower than its cell at every height, because a pot
/// with its walls on the cell's walls is the cube the player called "a block
/// with a picture on it". Rejected: **a pot a half cell tall**, with the
/// plant standing in it half a block down -- what a pot on a shelf really
/// is, and a collider, a step height and an aim box that all disagree with
/// the row.
pub const POT_BOXES: [([f32; 3], [f32; 3], bool); 9] = [
    // Foot, lower body, belly, shoulder, neck.
    ([4.0, 0.0, 4.0], [12.0, 1.0, 12.0], false),
    ([3.0, 1.0, 3.0], [13.0, 4.0, 13.0], false),
    ([2.0, 4.0, 2.0], [14.0, 10.0, 14.0], false),
    ([3.0, 10.0, 3.0], [13.0, 12.0, 13.0], false),
    // The earth, inside the rim.
    ([4.0, 12.0, 4.0], [12.0, 14.0, 12.0], true),
    // The rim: four walls a sixteenth thick round the earth.
    ([3.0, 12.0, 3.0], [13.0, 16.0, 4.0], false),
    ([3.0, 12.0, 12.0], [13.0, 16.0, 13.0], false),
    ([3.0, 12.0, 4.0], [4.0, 16.0, 12.0], false),
    ([12.0, 12.0, 4.0], [13.0, 16.0, 12.0], false),
];

/// The pot's boxes into the opaque pass, the clay in the pot's side
/// picture and the earth in its top's, one texel to a sixteenth.
pub(crate) fn pot(at: [f32; 3], clay: u32, earth: u32, light: u8, vertices: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    let (sky, block_light) = (light & 0x0F, (light >> 4) & 0x0F);
    const T: f32 = 1.0 / 16.0;
    let bite = crate::engine::mesh::BITE;
    for (from, to, is_earth) in POT_BOXES {
        let lo = from.map(|c| (c - bite) * T);
        let hi = to.map(|c| (c + bite) * T);
        for (face, corners) in box_faces(lo, hi) {
            // Nothing under the foot shows; the earth shows only its top.
            if face == 1 || (is_earth && face != 0) {
                continue;
            }
            let packed = pack_light(sky, block_light, 3, face as u8);
            let layer = if is_earth { earth } else { clay };
            let base = vertices.len() as u32;
            for corner in corners {
                vertices.push(
                    Vertex::new([at[0] + corner[0], at[1] + corner[1], at[2] + corner[2]], [0.0, 0.0], layer, packed)
                        .with_fine_uv(face_uv(face, corner)),
                );
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitive_shared::plant_form::form;
    use primitive_shared::types::{BLOCK_BRACKEN, BLOCK_FERN, BLOCK_HOP, PLANT_TOP};

    const SHAPED: [BlockId; 3] = [BLOCK_FERN, BLOCK_BRACKEN | PLANT_TOP, BLOCK_HOP];

    fn cells() -> impl Iterator<Item = [i32; 3]> {
        (-12..12).flat_map(|x| (-12..12).map(move |z| [x, 40 + (x & 1), z]))
    }

    #[test]
    fn every_shape_stays_inside_the_box_it_is_aimed_at() {
        let hang = Hanging { continues_below: true, cells_above: 1 };
        for block in SHAPED {
            for cell in cells() {
                let Some(shape) = shape(cell, block, form(block), hang) else {
                    panic!("{} drew no shape", primitive_shared::types::block_name(block));
                };
                let (lo, hi) = spot(cell, block).bounds();
                let inside = |p: [f32; 3]| (0..3).all(|a| p[a] >= lo[a] - 1e-4 && p[a] <= hi[a] + 1e-4);
                for strip in &shape.strips {
                    for corner in strip.corners {
                        assert!(inside(corner), "a strip of {block} at {cell:?} reaches {corner:?}, outside {lo:?}..{hi:?}");
                    }
                }
                // A box is on the texel grid, so it may round half a texel
                // past the box's own edge -- never more.
                let slack = 1.0 / 16.0;
                for cube in &shape.cubes {
                    for axis in 0..3 {
                        assert!(cube.to[axis] > cube.from[axis], "an empty box in {block}");
                        assert!(
                            cube.from[axis] / 16.0 >= lo[axis] - slack && cube.to[axis] / 16.0 <= hi[axis] + slack,
                            "a box of {block} at {cell:?} runs {:?}..{:?}, outside {lo:?}..{hi:?}",
                            cube.from,
                            cube.to
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_fern_is_fronds_out_of_one_crown() {
        for cell in cells() {
            let fern = shape(cell, BLOCK_FERN, form(BLOCK_FERN), Hanging::default()).unwrap();
            assert!(fern.strips.len() >= 30, "a fern of {} pieces", fern.strips.len());
            let middle = spot(cell, BLOCK_FERN).middle;
            // Every frond leaves from the crown: the rib's first corner of
            // its first leaflet is close to the middle and on the ground.
            for frond in fern.strips.chunks(6) {
                let rib = frond[0].corners[0];
                let off = ((rib[0] - middle[0]).powi(2) + (rib[2] - middle[1]).powi(2)).sqrt();
                assert!(off < 0.02 && rib[1] < 0.1, "a frond of the fern at {cell:?} starts at {rib:?}, off its crown");
            }
        }
    }

    #[test]
    fn a_brackens_fronds_leave_from_the_top_of_a_stalk_that_reaches_them() {
        // **"Папоротник висит в воздухе."** The bracken's top cell drew its
        // fronds from almost half way up with nothing under them, and the
        // stalk below ends at its own ceiling: a gap of daylight under every
        // bracken's leaves. Every frond must leave from the top of a stalk
        // that stands on the cell's floor.
        let top = BLOCK_BRACKEN | PLANT_TOP;
        for cell in cells() {
            let drawn = shape(cell, top, form(top), Hanging::default()).unwrap();
            let stalk = drawn.cubes.first().expect("a bracken's top with no stalk");
            assert_eq!(stalk.from[1], 0.0, "the stalk of a bracken at {cell:?} does not stand on its floor");
            for frond in drawn.strips.chunks(6) {
                let rib = frond[0].corners[0];
                assert!(
                    rib[1] * 16.0 <= stalk.to[1] + 1.0,
                    "a frond of the bracken at {cell:?} leaves at {} sixteenths, over a stalk {} tall",
                    rib[1] * 16.0,
                    stalk.to[1]
                );
            }
        }
    }

    #[test]
    fn a_bine_runs_through_its_cell_floor_and_ends_in_a_tip() {
        let cell = [5, 60, 9];
        let running = vine(cell, BLOCK_HOP, Hanging { continues_below: true, cells_above: 1 });
        let below = vine([5, 59, 9], BLOCK_HOP, Hanging { continues_below: false, cells_above: 2 });
        for (a, b) in running.strips.iter().zip(&below.strips) {
            // The foot of each strand in the upper cell is the top of the
            // same strand in the lower one.
            assert_eq!([a.corners[0][0], a.corners[0][2]], [b.corners[3][0], b.corners[3][2]]);
            assert!(!a.tip && b.tip);
        }
    }

    #[test]
    fn a_pot_is_narrower_than_its_cell_and_its_earth_is_where_the_plant_stands() {
        for (from, to, _) in POT_BOXES {
            for axis in [0, 2] {
                assert!(from[axis] >= 2.0 && to[axis] <= 14.0, "a box of the pot reaches its cell's wall: {from:?}..{to:?}");
            }
        }
        let earth = POT_BOXES.iter().find(|b| b.2).expect("earth in the pot");
        assert_eq!(earth.1[1] / 16.0, primitive_shared::types::POT_EARTH);
        let drop = primitive_shared::types::stand_drop(
            primitive_shared::types::BLOCK_FLOWER,
            primitive_shared::types::BLOCK_PLANTER,
            primitive_shared::types::BLOCK_AIR,
        );
        assert!((1.0 - drop - primitive_shared::types::POT_EARTH).abs() < 1e-6, "a flower in a pot stands {drop} down");
    }
}
