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
//! * A **frond** is one strip bent twice along its rachis, in two halves
//!   either side of it, wearing the frond picture at the width the picture's
//!   own outline is ([`FROND_OUTLINE`]) -- the pinnae are in the picture.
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
//! * **A fern's frond as one flat bent strip**, the whole picture across
//!   it -- the first drawing of it, a wisp of pale stalks from a step off --
//!   and then **as a palm's crown**, a rib with leaflets carved by the
//!   geometry. See [`fern`].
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

/// The texel a stalk is painted with: the frond picture's stipe, its
/// rachis column in its bottom row (`plants/fern_frond.png`).
pub const MIDRIB: [f32; 2] = [RACHIS_U, 15.5 / 16.0];

/// Where across the frond picture its rachis runs: the middle of column 7,
/// one texel wide (`tools/draw_fern.py`). Each half of a frond's strip wears
/// the seven and a half texels on its side; column 15 is left empty so the
/// two halves are the same width and a frond is not lopsided.
pub const RACHIS_U: f32 = 7.5 / 16.0;

/// **The frond picture's outline**: how far its pinnae reach either side of
/// the rachis's middle, in texels, at the foot, a third of the way up, two
/// thirds and the tip -- the knots a frond is bent at. A strip is cut to it
/// and wears exactly that much of the picture at each knot, so a texel of a
/// pinna is the same size all along the frond, and the strip throws no
/// corners of empty picture past the plant's aim box. The picture's pinnae
/// are drawn inside it (`tools/draw_fern.py`, `LENGTHS`).
pub const FROND_OUTLINE: [f32; 4] = [7.5, 7.5, 5.0, 0.5];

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

/// **A fern: a clump of fronds rising out of one crown and arching over**,
/// each frond one strip bent twice along its rachis and wearing the whole
/// frond picture -- the rachis down the middle, the pinnae drawn in it with
/// air between them. A bracken's top is the same fronds held out flatter off
/// the top of its stalk.
///
/// **Drawn from a photograph** ("переделай папоротник, чтобы он был как на
/// фото, только не так детально"): a frond is a thin rachis with narrow
/// pinnae standing out from it in pairs, longest at the foot and shorter to
/// the tip, and a fern is several of them leaving the ground together, the
/// young ones nearly upright and the old ones spread wide. So every frond
/// gets a stance of its own between the two, and with it its own height.
///
/// What it replaced, and why each went:
///
/// * **A rib with a leaflet hanging off each side, as a palm's crown is
///   drawn** (`mesh::frond_block`), the leaflet's width carved by the
///   geometry and the picture stretched across whatever width was left. The
///   pinnae came out a different size on every piece of every frond, and
///   from two blocks the fern was a grey star with the grass showing
///   through it (`fern_repro`'s "before"). Now **the picture's outline is the
///   strip's**: each knot is as wide as the picture's lance is there
///   ([`FROND_OUTLINE`]) and wears exactly that much of it, so a pinna is
///   the same shape wherever it is.
/// * **A bent strip, the whole picture across it, flat** -- the first
///   drawing, a wisp of pale stalks from a step off: a flat strip edge-on is
///   a line. The strip is still two halves either side of the rachis, the
///   pinnae's tips hanging a little below it as the photograph's do, so from
///   the side a frond is a shallow roof and never a line.
///
/// Rejected: **pinnae as geometry**, a quad a pinna -- "только не так
/// детально", and ten times the triangles of a fern that already costs
/// fewer than the one it replaced (6 a frond, four to six fronds).
pub fn fern(cell: [i32; 3], block: BlockId, look: Fern) -> Shape {
    let spot = spot(cell, block);
    let (lo, hi) = spot.bounds();
    let word = noise(cell, 0xF3A1);
    let count = look.fronds as u32 + (word % 3);
    let reach = spot.reach();
    let h = spot.height;
    let mut strips = Vec::with_capacity(count as usize * PIECES * 2);
    let mut cubes = Vec::new();
    // Where the fronds leave the plant: the crown on the ground for a fern,
    // the top of its stalk for a bracken.
    let foot = look.lift * h;
    if foot > 1.0 / 16.0 {
        cubes.push(cube_in(&spot, spot.middle, 0.0, [1.0, foot * 16.0, 1.0]));
    }
    // Half the widest of a frond, at its foot's pinnae: a share of the
    // plant, so a small fern is a small fern and not a fern of thin fronds.
    // **A fifth, for the pinnae's sake**: a pinna is a texel along the frond
    // and seven across, so the wider the strip the more slender the pinna.
    // At a seventh they came out of the renderer as planks -- a frond read
    // as a ladder -- and much wider than a fifth the fronds no longer fit
    // the aim box without being drawn short.
    let widest = 0.2 * h.max(0.6);
    let stance_seed = unit(word, 16);
    for i in 0..count {
        let jitter = (unit(word, 8 + (i % 3) * 8) - 0.5) * 0.5;
        let angle = spot.turn + i as f32 * std::f32::consts::TAU / count as f32 + jitter;
        let (sin, cos) = angle.sin_cos();
        // How spread this frond is, 0 nearly upright to 1 lying wide: the
        // golden step round the clump, so neighbours differ and a clump
        // always has both.
        let stance = (stance_seed + i as f32 * 0.618).fract();
        // The furthest a frond's tip can run before it leaves the box: the
        // box is square, so a frond toward its corner may run further than
        // one toward its side.
        let room = reach / cos.abs().max(sin.abs());
        let length = room * (0.75 + 0.25 * stance);
        let height = look.rise * (h - foot) * (1.0 - 0.45 * stance);
        let rib = arch(length, height, look.climb + 0.35 * stance, look.tip);
        let across = Vec3::new(-sin, 0.0, cos);
        let out = Vec3::new(cos, 0.0, sin);
        let point = |(d, y): (f32, f32)| Vec3::new(spot.middle[0], foot, spot.middle[1]) + out * d + Vec3::Y * y;
        // Each knot: the rachis there, and the pinnae's tips either side --
        // as wide as the picture's outline is at that height of it, and
        // hanging below the rachis more toward the frond's tip.
        let knots: [(Vec3, [Vec3; 2]); 4] = std::array::from_fn(|k| {
            let at = point(rib[k]);
            let w = widest * FROND_OUTLINE[k] / FROND_OUTLINE[0];
            let hang = Vec3::Y * (w * 0.45 * k as f32 / PIECES as f32);
            (at, [at - across * w - hang, at + across * w - hang])
        });
        // A frond near the box's wall is drawn shorter rather than cut: the
        // whole frond pulled in toward the crown until its widest corner is
        // inside, so its shape is the shape every frond has.
        let middle = Vec3::new(spot.middle[0], 0.0, spot.middle[1]);
        let mut fit = 1.0f32;
        for (at, edges) in &knots {
            for p in [*at, edges[0], edges[1]] {
                let off = p - middle;
                for (o, half) in [(off.x, (hi[0] - lo[0]) * 0.5), (off.z, (hi[2] - lo[2]) * 0.5)] {
                    if o.abs() > half {
                        fit = fit.min(half / o.abs());
                    }
                }
            }
        }
        let held = |p: Vec3| -> [f32; 3] {
            let q = middle + Vec3::new((p.x - middle.x) * fit, p.y, (p.z - middle.z) * fit);
            [q.x.clamp(lo[0], hi[0]), q.y.clamp(lo[1], hi[1]), q.z.clamp(lo[2], hi[2])]
        };
        for piece in 0..PIECES {
            let (a, b) = (piece, piece + 1);
            // Up the picture is out along the frond, its foot the bottom row.
            let (va, vb) = (1.0 - a as f32 / PIECES as f32, 1.0 - b as f32 / PIECES as f32);
            for side in 0..2 {
                let sign = if side == 0 { -1.0 } else { 1.0 };
                let (ua, ub) = (
                    RACHIS_U + sign * FROND_OUTLINE[a] / 16.0,
                    RACHIS_U + sign * FROND_OUTLINE[b] / 16.0,
                );
                strips.push(Strip {
                    corners: [held(knots[a].0), held(knots[b].0), held(knots[b].1[side]), held(knots[a].1[side])],
                    uv: [[RACHIS_U, va], [RACHIS_U, vb], [ub, vb], [ua, va]],
                    whole: false,
                    tip: false,
                });
            }
        }
    }
    Shape { strips, cubes }
}

/// How many pieces a frond is drawn in, end to end: two bends, which is the
/// fewest an arch reads as a curve with -- up out of the crown, over, and
/// down to the tip.
const PIECES: usize = 3;

/// The four knots of a frond's rachis, `(out, up)` from where it leaves:
/// a quadratic curve from the crown to a tip `length` out, its control point
/// `climb` of the way out, so a small `climb` leaves the crown nearly
/// upright; the arch's top is `height` and the tip comes down to `tip` of it.
///
/// **The knots are equal lengths of the rachis, not equal steps of the
/// curve's parameter**: the picture is laid along the frond by thirds
/// ([`FROND_OUTLINE`]), and an upright frond's first third of the parameter
/// is half its rachis -- its pinnae came out stretched at the foot and
/// crowded at the tip.
pub fn arch(length: f32, height: f32, climb: f32, tip: f32) -> [(f32, f32); 4] {
    // Shaped first with the top of the control point at one, then scaled so
    // the arch's highest point is `height`, whatever the control point did.
    let curve = |u: f32| -> (f32, f32) {
        let (b, c) = (2.0 * u * (1.0 - u), u * u);
        (b * climb * length + c * length, b * 1.0 + c * tip)
    };
    const STEPS: usize = 48;
    let samples: [(f32, f32); STEPS + 1] = std::array::from_fn(|k| curve(k as f32 / STEPS as f32));
    let top = samples.iter().map(|s| s.1).fold(f32::MIN, f32::max).max(1e-3);
    let scale = height / top;
    let mut along = [0.0f32; STEPS + 1];
    for k in 1..=STEPS {
        let (p, q) = (samples[k - 1], samples[k]);
        along[k] = along[k - 1] + ((q.0 - p.0).powi(2) + ((q.1 - p.1) * scale).powi(2)).sqrt();
    }
    let total = along[STEPS].max(1e-6);
    std::array::from_fn(|knot| {
        let want = total * knot as f32 / PIECES as f32;
        let k = along.iter().position(|&l| l >= want - 1e-6).unwrap_or(STEPS);
        let (d, y) = samples[k];
        (d, y * scale)
    })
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
            // Four fronds of six pieces at the fewest: below that a fern is
            // a few sticks and not a clump.
            assert!(fern.strips.len() >= 24, "a fern of {} pieces", fern.strips.len());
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
    fn a_fern_is_four_to_six_fronds_each_arching_over_and_cut_to_its_picture() {
        // "Переделай папоротник, чтобы он был как на фото": a clump of
        // fronds, each rising out of the crown, over the top of its arch and
        // down to a tip hanging below it. A frond that only rises is a stick;
        // one whose strip is wider than the picture's outline wears empty
        // picture past its pinnae and stretches them where it is narrower;
        // and the old palm-crown fern cost 30 to 42 pieces, so a redrawn one
        // that costs more is the photograph bought with the frame.
        for cell in cells() {
            let drawn = shape(cell, BLOCK_FERN, form(BLOCK_FERN), Hanging::default()).unwrap();
            let fronds = drawn.strips.len() / (PIECES * 2);
            assert_eq!(drawn.strips.len() % (PIECES * 2), 0, "a fern at {cell:?} with half a frond");
            assert!((4..=6).contains(&fronds), "a fern at {cell:?} of {fronds} fronds");
            assert!(drawn.strips.len() <= 42, "a fern at {cell:?} of {} pieces", drawn.strips.len());
            let middle = spot(cell, BLOCK_FERN).middle;
            let out = |p: [f32; 3]| ((p[0] - middle[0]).powi(2) + (p[2] - middle[1]).powi(2)).sqrt();
            for frond in drawn.strips.chunks(PIECES * 2) {
                // The rachis at its four knots: the first corner of each
                // piece's first half, and the last piece's far end.
                let mut rib: Vec<[f32; 3]> = frond.iter().step_by(2).map(|s| s.corners[0]).collect();
                rib.push(frond[(PIECES - 1) * 2].corners[1]);
                let top = rib.iter().map(|p| p[1]).fold(f32::MIN, f32::max);
                let tip = rib[PIECES];
                assert!(top > rib[0][1] + 0.2, "a frond of the fern at {cell:?} never rises: {rib:?}");
                // Half a texel at the least: the most spread fronds hang their
                // tips only a little, as the photograph's do.
                assert!(tip[1] < top - 1.0 / 32.0, "a frond of the fern at {cell:?} does not come down to its tip: {rib:?}");
                assert!(out(tip) > out(rib[0]) + 0.1, "a frond of the fern at {cell:?} does not reach out: {rib:?}");
                for strip in frond {
                    // The rachis is the picture's column 7 and the edges
                    // are inside the outline, never past column 15.
                    assert!((strip.uv[0][0] - RACHIS_U).abs() < 1e-6 && (strip.uv[1][0] - RACHIS_U).abs() < 1e-6);
                    for uv in [strip.uv[2], strip.uv[3]] {
                        let reach = (uv[0] - RACHIS_U).abs() * 16.0;
                        assert!(reach <= FROND_OUTLINE[0] + 1e-4 && uv[0] >= 0.0 && uv[0] <= 15.0 / 16.0 + 1e-6);
                    }
                }
            }
        }
    }

    #[test]
    fn a_frond_picture_keeps_its_pinnae_inside_the_outline_its_strip_is_cut_to() {
        // The strip wears `FROND_OUTLINE` of the picture at each knot and
        // nothing past it: a pinna drawn wider than the outline is a pinna
        // cut off square in the middle of a frond. Read from the picture the
        // game ships, so redrawing it without `tools/draw_fern.py` is caught.
        let png = crate::embedded::texture("plants/fern_frond.png").expect("the frond picture is embedded");
        let picture = image::load_from_memory(png).expect("the frond picture decodes").to_rgba8();
        assert_eq!(picture.dimensions(), (16, 16));
        let outline = |s: f32| -> f32 {
            let knot = (s * PIECES as f32).min(PIECES as f32 - 1e-4);
            let k = knot.floor() as usize;
            let t = knot - k as f32;
            FROND_OUTLINE[k] + (FROND_OUTLINE[k + 1] - FROND_OUTLINE[k]) * t
        };
        for y in 0..16u32 {
            // The row's narrower edge, out along the frond: its top.
            let s = (16 - y) as f32 / 16.0;
            for x in 0..16u32 {
                if picture.get_pixel(x, y)[3] == 0 {
                    continue;
                }
                let reach = (x as f32 + if x as f32 >= RACHIS_U * 16.0 { 1.0 } else { 0.0 } - RACHIS_U * 16.0).abs();
                assert!(
                    reach <= outline(s) + 1e-4,
                    "texel ({x}, {y}) of the frond picture reaches {reach} texels from the rachis, past the outline's {}",
                    outline(s)
                );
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
