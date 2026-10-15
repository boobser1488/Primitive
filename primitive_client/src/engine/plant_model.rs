//! **The plants that are not a cross**: a fern's fronds and a bine hanging
//! down. What shape each plant takes is `primitive_shared::plant_form`; this
//! is the drawing of it.
//!
//! ## Where a shape stands
//!
//! **Inside the box the plant is aimed at** -- `plant_spot::Spot` gives
//! every plant a middle, a turn, a reach and a height, and the crosshair and
//! the cracks stop at `Spot::bounds` -- **all but a fern's fronds**.
//!
//! A fern is knee high and a block and a half across ("папоротник слишком
//! маленький"), and a cell's box is three quarters of a block: held to it,
//! its fronds were half a block long and bent double to look like fronds at
//! all. So the fronds stand out over the cells round the plant, up to
//! [`FROND_SPREAD`] from the crown and never above the cell's ceiling, the
//! way a palm's leaflets do -- and the aim box, the cracks and the collider
//! stay the cell's. Clicking a frond out over the next cell aims at that
//! cell, which is what the grass under a fern always did; the crown is
//! where a fern is pulled up. Rejected: **an aim box as wide as the
//! fronds**, which would cover four cells' worth of ground and let a fern
//! eat the clicks meant for the flowers and the turf round it.
//! `every_shape_stays_inside_the_box_it_is_aimed_at` holds everything
//! else to the box and the fronds to their spread.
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
//!   drawn with whole pictures for exactly that reason, and sways. A fern's
//!   fronds and a bracken's stalk sway too, on a coordinate inside one
//!   picture that keeps the reach (`mesh::PART_UV_BIT`) -- they stood still
//!   while the stalk under a bracken bent ("не анимируется верхняя часть").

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
    /// **How far along the plant each corner is from its root**, as the
    /// height a cross's corner would stand at to sway as far
    /// (`mesh::Root::reach`), or `None` to read the corner's own height.
    ///
    /// For a frond: the height its foot leaves the plant at, and the length
    /// of rachis out to the corner on top. Read by height alone, a frond
    /// that runs out nearly level swayed as one stiff plank by the height
    /// of its foot, and its drooping tip -- a little lower than its knee --
    /// swayed *less* than the knee: the end of the leaf lagging the leaf,
    /// «папоротник и его головка двигаются немного отдельно». Along the
    /// rachis, a frond bends from its foot like the lever it is, and its tip
    /// is the part of it that moves most.
    pub along: Option<[f32; 4]>,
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

/// **A fern: a clump of fronds leaving one crown at a slant**, each frond
/// one strip bent twice along its rachis and wearing the whole frond picture
/// -- the rachis down the middle, the pinnae drawn in it with air between
/// them. A bracken's top is the same fronds held out lower off the top of
/// its stalk.
///
/// **Drawn from a photograph** ("переделай папоротник, чтобы он был как на
/// фото, только не так детально"): a frond is a thin rachis with narrow
/// pinnae standing out from it in pairs, longest at the foot and shorter to
/// the tip, and a fern is several of them leaving the ground together.
///
/// **Knee high, and nearly straight** ("папоротник слишком маленький и
/// листья не должны так сильно загибаться"). The first drawing of this kept
/// every frond inside the plant's aim box -- three quarters of a cell -- so
/// a frond was half a block long, and to look like a fern at that size it
/// was bent hard: up out of the crown, over, and its tip back down to the
/// grass. Now a frond is about a block long (`Fern::length`), leaves the
/// crown at its own slant between the two of `Fern::slant`, runs straight
/// for two thirds of its length and bends only gently in the last
/// ([`BENDS`]), so its tip is at most a little below its highest point.
/// The clump stands out of its cell into the cells round it, as a palm's
/// leaflets do; **the aim box does not follow**, see the module note.
///
/// What it replaced, and why each went:
///
/// * **A rib with a leaflet hanging off each side, as a palm's crown is
///   drawn** (`mesh::frond_block`), the leaflet's width carved by the
///   geometry and the picture stretched across whatever width was left. The
///   pinnae came out a different size on every piece of every frond, and
///   from two blocks the fern was a grey star with the grass showing
///   through it. Now **the picture's outline is the strip's**: each knot is
///   as wide as the picture's lance is there ([`FROND_OUTLINE`]) and wears
///   exactly that much of it, so a pinna is the same shape wherever it is.
/// * **A bent strip, the whole picture across it, flat** -- a wisp of pale
///   stalks from a step off: a flat strip edge-on is a line. The strip is
///   still two halves either side of the rachis, the pinnae's tips hanging a
///   little below it as the photograph's do, so from the side a frond is a
///   shallow roof and never a line.
///
/// Rejected: **pinnae as geometry**, a quad a pinna -- "только не так
/// детально", and ten times the triangles (6 a frond now, four to six
/// fronds: 72 at the most, what the palm-crown fern cost).
pub fn fern(cell: [i32; 3], block: BlockId, look: Fern) -> Shape {
    let spot = spot(cell, block);
    let word = noise(cell, 0xF3A1);
    let count = look.fronds as u32 + (word % 3);
    let h = spot.height;
    let mut strips = Vec::with_capacity(count as usize * PIECES * 2);
    let mut cubes = Vec::new();
    // Where the fronds leave the plant: the crown on the ground for a fern,
    // the top of its stalk for a bracken.
    let foot = look.lift * h;
    if foot > 1.0 / 16.0 {
        cubes.push(cube_in(&spot, spot.middle, 0.0, [1.0, foot * 16.0, 1.0]));
    }
    let crown = Vec3::new(spot.middle[0], foot, spot.middle[1]);
    let stance_seed = unit(word, 16);
    // **Where each frond leaves the plant: a ring round the crown, not its
    // one middle point** ("листья растут из одной точки"). A fern's fronds
    // come up out of a rhizome a hand across, each from its own bud, and a
    // bracken's pinnae leave its stalk one above the other; every frond
    // drawn out of one point made a clump that read as a pinwheel pinned to
    // the ground. On the ground, a ring a little over a texel to two texels
    // out; on a bracken, the stalk's own width round and a texel or two down
    // it per frond -- off the stalk the frond would hang in the air beside it
    // ("папоротник висит в воздухе", `a_brackens_fronds_leave_...`).
    let on_stalk = foot > 1.0 / 16.0;
    for i in 0..count {
        let jitter = (unit(word, 8 + (i % 3) * 8) - 0.5) * 0.5;
        let angle = spot.turn + i as f32 * std::f32::consts::TAU / count as f32 + jitter;
        let (sin, cos) = angle.sin_cos();
        // How spread this frond is, 0 the steepest to 1 the lowest: the
        // golden step round the clump, so neighbours differ and a clump
        // always has both.
        let stance = (stance_seed + i as f32 * 0.618).fract();
        let slant = look.slant[1] + (look.slant[0] - look.slant[1]) * stance;
        // A plant's own size, and a little of the frond's own on top.
        let length = look.length * h * (0.9 + 0.2 * unit(word, (i % 4) * 8));
        // Half the widest of a frond, at its foot's pinnae. **A quarter of
        // its length, for the pinnae's sake**: a pinna is a texel along the
        // frond and seven across, so the wider the strip the more slender
        // the pinna; much narrower and they come out of the renderer as
        // planks, a frond reading as a ladder.
        let widest = 0.24 * length;
        let across = Vec3::new(-sin, 0.0, cos);
        let out = Vec3::new(cos, 0.0, sin);
        let bud = unit(word.rotate_left(5 * i + 3), 0);
        let base = if on_stalk {
            // Down the stalk by up to a fifth of the height it is held at,
            // never under the stalk's own foot.
            let down = (0.2 * foot * (i as f32 / count as f32 + 0.3 * bud)).min(foot - 1.0 / 16.0);
            crown + out * (0.5 / 16.0) - Vec3::Y * down
        } else {
            crown + out * (0.06 + 0.08 * bud) + across * ((bud - 0.5) * 0.04)
        };
        // The rachis: three straight pieces, each turned down from the slant
        // by its bend.
        let mut rib = [base; PIECES + 1];
        for piece in 0..PIECES {
            let pitch = (slant - BENDS[piece]).to_radians();
            rib[piece + 1] = rib[piece] + (out * pitch.cos() + Vec3::Y * pitch.sin()) * (length / PIECES as f32);
        }
        // Each knot: the rachis there, and the pinnae's tips either side --
        // as wide as the picture's outline is at that height of it, and
        // hanging a little below the rachis toward the frond's tip.
        let knots: [(Vec3, [Vec3; 2]); PIECES + 1] = std::array::from_fn(|k| {
            let at = rib[k];
            let w = widest * FROND_OUTLINE[k] / FROND_OUTLINE[0];
            let hang = Vec3::Y * (w * 0.3 * k as f32 / PIECES as f32);
            (at, [at - across * w - hang, at + across * w - hang])
        });
        // A frond that would stand further out than `FROND_SPREAD` is drawn
        // shorter rather than cut: the whole of it pulled in toward its own
        // foot, so its shape is the shape every frond has. Measured from the
        // foot against what the ring left of the spread, so the clump as a
        // whole still ends at `FROND_SPREAD` from its crown.
        let room = FROND_SPREAD - ((base - crown) * Vec3::new(1.0, 0.0, 1.0)).length();
        let mut fit = 1.0f32;
        for (at, edges) in &knots {
            for p in [*at, edges[0], edges[1]] {
                let off = (p - base) * Vec3::new(1.0, 0.0, 1.0);
                if off.length() > room {
                    fit = fit.min(room / off.length());
                }
            }
        }
        // Never under the ground nor through the ceiling of its cell: a
        // frond is drawn over the grass and under whatever is above.
        let held = |p: Vec3| -> [f32; 3] {
            let q = base + (p - base) * fit;
            [q.x, q.y.clamp(0.0, 1.0), q.z]
        };
        // How far along the frond each knot is, for the wind (`Strip::along`):
        // its foot's height, and the rachis out to it.
        let along = |k: usize| base.y + fit * length * k as f32 / PIECES as f32;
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
                    along: Some([along(a), along(b), along(b), along(a)]),
                });
            }
        }
    }
    Shape { strips, cubes }
}

/// How many pieces a frond is drawn in, end to end: two bends, the fewest a
/// frond reads as straight with a gentle droop at its end with -- and the
/// picture's outline is laid along it by the same thirds.
const PIECES: usize = 3;

/// **How far each piece of a frond is turned down from its slant**, in
/// degrees, foot to tip: the first two thirds nearly one straight line and
/// the last bent gently down. "Листья не должны так сильно загибаться": the
/// first drawing's fronds rose, turned over and came down to the grass.
/// Forty degrees on the last third leaves the lowest frond's tip a few
/// sixteenths under its highest point and a steep one still rising.
pub const BENDS: [f32; PIECES] = [0.0, 8.0, 40.0];

/// **The farthest a frond reaches from its crown along the ground**, in
/// blocks, pinnae and all: a clump about a block and a half across, knee
/// high. Past the cell's walls, on purpose -- see the module note for why
/// the aim box stays where it was.
pub const FROND_SPREAD: f32 = 0.85;

#[cfg(test)]
thread_local! {
    /// **A bine as it was drawn before its picture repeated** -- once, corner
    /// to corner, down the whole cell -- for the "before" of `bine_repro`.
    pub(crate) static BINE_AS_BEFORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Half the width of one strand of a bine, in blocks.
pub const STRAND_HALF: f32 = 0.13;

/// **How many times a strand's picture repeats down one cell**: as many as
/// its width goes into the cell's height, to the whole picture, so a texel
/// is as tall as it is wide.
///
/// "лианы на деревьях растянуты (а точнее их текстура)". A strand is a
/// quarter of a block wide and a whole block tall, and it wore its sixteen
/// by sixteen picture corner to corner: sixteen texels across a quarter of
/// a block and sixteen down a whole one, every texel four times as tall as
/// it was wide -- the leaves drawn round, standing as tall narrow
/// lozenges. Three ways out, and the two not taken:
///
/// * **A wider strand** -- a whole block, as a cross is. The picture would
///   sit right, and a bine would be a curtain: three of them a cell is a
///   bush hanging off a bough, and the length is the one thing the owner
///   said to leave alone, so the shape stays as it is.
/// * **A narrower piece of the picture** -- the four texels round the stem,
///   the whole height. A texel to a sixteenth, as a model face is; and the
///   leaves, which are what says hop and not string, are cut off at both
///   sides of every strand.
/// * **The whole picture, repeated down the strand (chosen).** Every leaf
///   stays round and stays whole, a quarter of the size it was drawn at,
///   and the stem runs on from one repeat into the next because the picture
///   was drawn to: it leaves the bottom row where it enters the top. A plain
///   coordinate, whole pictures, so the strand still sways (`sway`) -- a
///   place in the picture (`FINE_UV_BIT`) has no room for the wind.
///
/// Four, not the 3.85 the width says: a whole number of pictures is what a
/// plain coordinate can carry, and the four per cent it leaves is less than
/// the strand's own width moves by where `held` clamps it to its cell.
pub const STRAND_REPEATS: f32 = 4.0;

/// How much of the last cell of a bine is the tip's own picture, from its
/// foot: one repeat's height, so the tip is drawn at the density the rest of
/// the strand is, once, at its end -- rather than four tips one over another.
const TIP_HEIGHT: f32 = 1.0 / STRAND_REPEATS;

/// **A bine**: three strands hanging the height of the cell, each on its own
/// line through the cell and turned its own way, carried on into the cell
/// below; where nothing hangs below, the strand ends in the tip.
///
/// Each strand wears its picture [`STRAND_REPEATS`] times down the cell, so
/// a texel is square; in the last cell the bottom repeat is the tip's picture
/// and the rest the bine's, two strips one over the other, the upper first.
pub fn vine(cell: [i32; 3], block: BlockId, hanging: Hanging) -> Shape {
    #[cfg(test)]
    let as_before = BINE_AS_BEFORE.with(std::cell::Cell::get);
    #[cfg(not(test))]
    let as_before = false;
    let spot = spot(cell, block);
    let (lo, hi) = spot.bounds();
    // From the column, as the spot is: the strands of one bine are the same
    // strands in every cell of it.
    let word = cell_hash(cell[0], 0x0B1E, cell[2]);
    let mut strips = Vec::with_capacity(6);
    for s in 0..3u32 {
        let bits = cell_hash(s as i32, word as i32, 0x41E);
        let angle = unit(bits, 0) * std::f32::consts::PI;
        let (sin, cos) = angle.sin_cos();
        let half = STRAND_HALF;
        let reach = spot.reach();
        let c = [
            spot.middle[0] + (unit(bits, 8) - 0.5) * reach,
            spot.middle[1] + (unit(bits, 16) - 0.5) * reach,
        ];
        let held = |x: f32, z: f32| [x.clamp(lo[0], hi[0]), z.clamp(lo[2], hi[2])];
        let a = held(c[0] - cos * half, c[1] - sin * half);
        let b = held(c[0] + cos * half, c[1] + sin * half);
        // One strip from `foot` to `head`, its picture repeated as many
        // times as that is repeats long -- whole ones, which both pieces
        // below are.
        let piece = |foot: f32, head: f32, tip: bool| {
            let repeats = ((head - foot) * STRAND_REPEATS).round();
            Strip {
                corners: [[a[0], foot, a[1]], [b[0], foot, b[1]], [b[0], head, b[1]], [a[0], head, a[1]]],
                uv: [[0.0, repeats], [1.0, repeats], [1.0, 0.0], [0.0, 0.0]],
                whole: true,
                along: None,
                tip,
            }
        };
        if as_before {
            // The picture once, corner to corner, the tip a whole cell.
            let mut whole = piece(0.0, 1.0, !hanging.continues_below);
            whole.uv = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
            strips.push(whole);
        } else if hanging.continues_below {
            strips.push(piece(0.0, 1.0, false));
        } else {
            strips.push(piece(TIP_HEIGHT, 1.0, false));
            strips.push(piece(0.0, TIP_HEIGHT, true));
        }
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
        for (i, (corner, uv)) in strip.corners.into_iter().zip(strip.uv).enumerate() {
            let position = [at[0] + corner[0], at[1] + corner[1], at[2] + corner[2]];
            let lever = strip.along.map_or(corner[1], |along| along[i]);
            let reach = sway.map_or(0, |root| crate::engine::sway::reach_bits(root.reach(lever)));
            // **A frond that sways wears a part coordinate** (`mesh::PART_UV_BIT`):
            // the fine one has no room for the reach, and a fern drawn with
            // it stood stiff over a stalk bending in the same wind.
            // ...and every corner names the cell it is held in, so the head,
            // the fronds and the stalk read one wind (`sway::ANCHOR_SHIFT`).
            let root = [at[0], at[2]];
            let vertex = if strip.whole {
                Vertex::tinted(position, uv, layer, up, art.tint).swaying(reach).anchored(root)
            } else if sway.is_some() {
                Vertex::tinted(position, [0.0, 0.0], layer, up, art.tint).with_part_uv(uv).swaying(reach).anchored(root)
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
                // A bracken's stalk bends with the cross under it and the
                // fronds over it, or the plant would kink at both ends of it.
                let reach = sway.map_or(0, |root| crate::engine::sway::reach_bits(root.reach(corner[1])));
                let vertex =
                    Vertex::tinted([at[0] + corner[0], at[1] + corner[1], at[2] + corner[2]], [0.0, 0.0], art.shape, packed, art.tint);
                vertices.push(if sway.is_some() {
                    vertex.with_part_uv(MIDRIB).swaying(reach).anchored([at[0], at[2]])
                } else {
                    vertex.with_fine_uv(MIDRIB)
                });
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
#[path = "plant_model_tests.rs"]
mod tests;
