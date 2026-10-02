//! **The plants that are not a cross**: a fern's fronds, a flower's head on
//! its stalks, a shrub of small cubes, a bine hanging down. What shape each
//! plant takes is `primitive_shared::plant_form`; this is the drawing of it.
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
//! * A **frond** and a **bine** are strips of a picture drawn for them, the
//!   whole width of the picture across the strip, its length along it.
//! * A **shrub's cube** wears its foliage picture one texel to a sixteenth,
//!   read off the cube's place in the cell (`mesh::face_uv`) -- the rule every
//!   model box in the game keeps, so a shrub reads as the same grain as the
//!   leaves of the tree over it.
//! * A **flower, a berry, a cone and a stalk** are boxes of one colour, and
//!   that colour is **a texel of the plant's own picture** ([`Dabs`]): the
//!   petals of the poppy's picture, the berries of the bush's, the green of
//!   its stalk. Read off the picture when the atlas is built, so a redrawn
//!   flower is a re-coloured head with no number to change here.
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
//! * **Painting the head into the picture and drawing the box over it.** The
//!   bloom would be there twice, once flat and once standing. A plant with a
//!   head wears its leaves on the cross (`blocks.toml`, its `side`) and its
//!   flowers as boxes; out of its season it wears the leaves alone.
//! * **A wind for the boxes.** The sway lives in the coordinate word's spare
//!   bits, and a fine coordinate has none spare (`Vertex::swaying`); a bine is
//!   drawn with whole pictures for exactly that reason, and sways.

use glam::Vec3;
use primitive_shared::plant_form::{Clump, Fern, Form, Head};
use primitive_shared::plant_spot::{spot, Spot};
use primitive_shared::types::BlockId;

use crate::engine::mesh::{cell_hash, face_uv, pack_light, Vertex};

/// A colour off a picture: where in the picture the texel is, as a place in
/// it (0..1, the texel's middle).
pub type Dab = [f32; 2];

/// **The colours a plant's boxes are painted with**, read off its pictures.
///
/// `bloom` is up to three texels of the flower, berry or cone -- lightest,
/// middle and darkest of what in the bloom picture is not leaf -- and `stem`
/// one texel of the leaves' green.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Dabs {
    pub bloom: [Dab; 3],
    /// How many of `bloom` were found: nought for a picture with no flower
    /// in it, which is what a picked bush is.
    pub blooms: u8,
    pub stem: Option<Dab>,
}

/// What a pixel is, for [`Dabs::read`].
fn is_leaf(r: f32, g: f32, b: f32) -> bool {
    g >= r && g >= b
}

impl Dabs {
    /// The colours of `bloom`'s flower and `leaves`' stalk.
    ///
    /// **A flower is what is not leaf**: an opaque texel whose green is not
    /// the strongest of its three, and not so dark it is a shadow. That is
    /// petals of every colour, a white umbel and a brown cob alike.
    ///
    /// **A berry is stricter** (`fruit`): bright and strongly coloured, or
    /// blue. Without it a picked bush's brown twigs were read as fruit, and
    /// the bare bush grew a crop of brown berries.
    pub fn read(bloom: &image::RgbaImage, leaves: &image::RgbaImage, fruit: bool) -> Dabs {
        let (w, h) = (bloom.width().max(1) as f32, bloom.height().max(1) as f32);
        let mut found: Vec<(f32, Dab)> = Vec::new();
        for (x, y, p) in bloom.enumerate_pixels() {
            if p[3] < 128 {
                continue;
            }
            let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
            let lum = 0.299 * r + 0.587 * g + 0.114 * b;
            if is_leaf(r, g, b) || lum <= 50.0 {
                continue;
            }
            if fruit {
                let (most, least) = (r.max(g).max(b), r.min(g).min(b));
                let vivid = most > 120.0 && (most - least) / most > 0.4;
                let blue = b > r && b > g;
                if !(vivid || blue) {
                    continue;
                }
            }
            found.push((lum, [(x as f32 + 0.5) / w, (y as f32 + 0.5) / h]));
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut dabs = Dabs::default();
        if !found.is_empty() {
            let picks = [0, found.len() / 2, found.len() - 1];
            for (slot, &at) in picks.iter().enumerate() {
                dabs.bloom[slot] = found[at].1;
            }
            dabs.blooms = found.len().min(3) as u8;
        }
        let (lw, lh) = (leaves.width().max(1) as f32, leaves.height().max(1) as f32);
        let mut greens: Vec<(f32, Dab)> = leaves
            .enumerate_pixels()
            .filter(|(_, _, p)| p[3] >= 128 && is_leaf(f32::from(p[0]), f32::from(p[1]), f32::from(p[2])))
            .map(|(x, y, p)| {
                let lum = 0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]);
                (lum, [(x as f32 + 0.5) / lw, (y as f32 + 0.5) / lh])
            })
            .collect();
        greens.sort_by(|a, b| a.0.total_cmp(&b.0));
        dabs.stem = greens.get(greens.len() / 2).map(|g| g.1);
        dabs
    }
}

/// Which pictures a shaped plant is drawn with, from the atlas.
#[derive(Debug, Clone, Copy)]
pub struct Art {
    /// The cross under a head: the plant's leaves.
    pub leaves: u32,
    /// What the shape itself wears: the frond, the shrub's foliage, the
    /// bine.
    pub shape: u32,
    /// The picture the flower's colours are read off: the plant's own top
    /// picture, the one its icon is.
    pub bloom: u32,
    /// The bine's last cell, which ends in a tip rather than running on.
    pub tip: u32,
    pub dabs: Dabs,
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

/// What a box is painted with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paint {
    /// The shape's picture at one texel a sixteenth: a shrub's foliage.
    Foliage,
    /// One colour of the bloom picture.
    Bloom(usize),
    /// The stalk's green, off the leaves' picture.
    Stem,
}

/// One box of a shape, in sixteenths of the cell, already on the texel grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cube {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub paint: Paint,
}

/// A shape, before it is turned into vertices: what a test can read without
/// an atlas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shape {
    pub strips: Vec<Strip>,
    pub cubes: Vec<Cube>,
    /// Whether the leaves' cross is drawn under it.
    pub cross: bool,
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
fn cube_in(spot: &Spot, centre: [f32; 2], foot: f32, size: [f32; 3], paint: Paint) -> Cube {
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
    Cube { from, to, paint }
}

/// **A fern**: fronds out of the crown, each rising, arching and drooping
/// at the tip, as wide at its foot as a hand and narrowing to nothing.
///
/// Three pieces a frond. Two looked like a tent; four bought nothing a player
/// could see at the distance shapes are drawn, and cost a third more.
pub fn fern(cell: [i32; 3], block: BlockId, look: Fern) -> Shape {
    let spot = spot(cell, block);
    let (lo, hi) = spot.bounds();
    let word = noise(cell, 0xF3A1);
    let count = look.fronds as u32 + (word % 3);
    let reach = spot.reach();
    let mut strips = Vec::with_capacity(count as usize * 3);
    const PIECES: usize = 3;
    for i in 0..count {
        let jitter = (unit(word, 8 + (i % 3) * 8) - 0.5) * 0.5;
        let angle = spot.turn + i as f32 * std::f32::consts::TAU / count as f32 + jitter;
        let (sin, cos) = angle.sin_cos();
        // The furthest a frond can run before its foot-width corner leaves
        // the box: the box is square, so a frond toward its corner may run
        // further than one toward its side.
        let length = reach / cos.abs().max(sin.abs()) * (0.82 + 0.18 * unit(word, (i % 4) * 8));
        let width = 0.15 * spot.height.max(0.5);
        let point = |s: f32| -> Vec3 {
            let rise = look.rise * spot.height;
            let y = look.lift * spot.height + rise * (1.9 * s - 1.5 * s * s) * 1.6;
            Vec3::new(spot.middle[0] + cos * length * s, y.clamp(0.01, spot.height), spot.middle[1] + sin * length * s)
        };
        let across = Vec3::new(-sin, 0.0, cos);
        for piece in 0..PIECES {
            let (s0, s1) = (piece as f32 / PIECES as f32, (piece + 1) as f32 / PIECES as f32);
            let w0 = width * (1.0 - 0.8 * s0);
            let w1 = width * (1.0 - 0.8 * s1);
            let (a, b) = (point(s0), point(s1));
            let held = |p: Vec3| -> [f32; 3] {
                [p.x.clamp(lo[0], hi[0]), p.y.clamp(lo[1], hi[1]), p.z.clamp(lo[2], hi[2])]
            };
            // The edges a little lower than the rib, the way a frond hangs
            // off its stalk: flat, a strip edge-on vanishes.
            let droop = |w: f32| Vec3::new(0.0, -w * 0.3, 0.0);
            strips.push(Strip {
                corners: [
                    held(a - across * w0 + droop(w0)),
                    held(a + across * w0 + droop(w0)),
                    held(b + across * w1 + droop(w1)),
                    held(b - across * w1 + droop(w1)),
                ],
                uv: [[0.0, 1.0 - s0], [1.0, 1.0 - s0], [1.0, 1.0 - s1], [0.0, 1.0 - s1]],
                whole: false,
                tip: false,
            });
        }
    }
    Shape { strips, cubes: Vec::new(), cross: false }
}

/// **A shrub of small cubes**: one large cube at the foot, the rest heaped
/// round and over it, narrower toward the top by the shape's taper.
pub fn clump(cell: [i32; 3], block: BlockId, look: Clump, berries: u8) -> Shape {
    let spot = spot(cell, block);
    let word = noise(cell, 0xC1A9);
    let more = noise(cell, 0x5B0C);
    let count = look.cubes as u32 + word % 3;
    let reach = spot.reach();
    let tall = (look.height * 16.0).max(3.0);
    let mut cubes = Vec::with_capacity(count as usize + 4);
    for i in 0..count {
        let bits = cell_hash(i as i32, word as i32, more as i32);
        let size = (look.size as f32 - (bits % 3) as f32).max(2.0);
        // Lower cubes first and bigger: a mound, not a cloud.
        let rise = if i == 0 { 0.0 } else { unit(bits, 8) * (tall - size).max(0.0) };
        let narrow = 1.0 - look.taper * (rise / tall.max(1.0));
        let spread = (reach - size / 32.0).max(0.0) * narrow;
        let angle = unit(bits, 16) * std::f32::consts::TAU;
        let out = if i == 0 { 0.0 } else { spread * (0.35 + 0.65 * unit(bits, 24)) };
        let centre = [spot.middle[0] + angle.cos() * out, spot.middle[1] + angle.sin() * out];
        let height = if i == 0 { (tall * 0.75).max(size).min(tall) } else { size };
        cubes.push(cube_in(&spot, centre, rise / 16.0, [size, height, size], Paint::Foliage));
    }
    // Berries, flowers: single texels on the outside of the heap, where the
    // eye finds them -- on a cube's top or its side, never inside it.
    for b in 0..berries as u32 {
        let bits = cell_hash(b as i32 + 17, word as i32, more as i32 ^ 0x77);
        let host = cubes[(bits % cubes.len() as u32) as usize];
        let side = (bits >> 8) % 5;
        let (x, y, z) = (
            host.from[0] + ((bits >> 12) % (host.to[0] - host.from[0]).max(1.0) as u32) as f32,
            host.from[1] + ((bits >> 16) % (host.to[1] - host.from[1]).max(1.0) as u32) as f32,
            host.from[2] + ((bits >> 20) % (host.to[2] - host.from[2]).max(1.0) as u32) as f32,
        );
        let at = match side {
            0 => [x, host.to[1], z],
            1 => [host.to[0], y, z],
            2 => [host.from[0] - 1.0, y, z],
            3 => [x, y, host.to[2]],
            _ => [x, y, host.from[2] - 1.0],
        };
        let centre = [(at[0] + 0.5) / 16.0, (at[2] + 0.5) / 16.0];
        cubes.push(cube_in(&spot, centre, at[1] / 16.0, [1.0, 1.0, 1.0], Paint::Bloom((bits >> 24) as usize % 3)));
    }
    Shape { strips: Vec::new(), cubes, cross: false }
}

/// **A flower's head on its stalks**, over the leaves' cross.
pub fn head(cell: [i32; 3], block: BlockId, kind: Head, blooms: bool) -> Shape {
    let spot = spot(cell, block);
    let word = noise(cell, 0x4EAD);
    let h = spot.height;
    let reach = spot.reach();
    let mut cubes = Vec::new();
    let stalks: u32 = match kind {
        Head::Umbel => 2 + word % 2,
        Head::Globe => 1 + word % 2,
        Head::Spike => 1 + word % 2,
        Head::Cob => 1,
        Head::Berry => 1,
    };
    for s in 0..stalks {
        let bits = cell_hash(s as i32, word as i32, 0x57A1);
        let angle = spot.turn + unit(bits, 0) * std::f32::consts::TAU;
        let out = if stalks == 1 { 0.15 * reach * unit(bits, 8) } else { reach * (0.3 + 0.35 * unit(bits, 8)) };
        let centre = [spot.middle[0] + angle.cos() * out, spot.middle[1] + angle.sin() * out];
        // The head stands at the top of the plant, a little lower on the
        // second stalk so two flowers are two flowers and not a pair.
        let top = h * (0.92 - 0.12 * s as f32 - 0.06 * unit(bits, 16));
        let (head_size, head_tall): (f32, f32) = match kind {
            Head::Umbel => (4.0, 1.0),
            Head::Globe => (2.0 + (bits >> 24) as f32 % 2.0, 2.0),
            Head::Spike => (2.0, (top * 16.0 * 0.55).max(3.0)),
            Head::Cob => (2.0, 5.0),
            Head::Berry => (2.0, 2.0),
        };
        let head_foot = match kind {
            Head::Berry => h * 0.45,
            _ => (top - head_tall / 16.0).max(0.1),
        };
        // The stalk, from the leaves to the head, and only where it shows
        // over the leaves' own picture.
        let stalk_foot = (h * 0.3).min(head_foot);
        if head_foot - stalk_foot > 1.0 / 16.0 {
            cubes.push(cube_in(&spot, centre, stalk_foot, [1.0, (head_foot - stalk_foot) * 16.0, 1.0], Paint::Stem));
        }
        if !blooms {
            continue;
        }
        match kind {
            Head::Spike => {
                // Flowers up the stem, narrowing to the tip, every other
                // tier the darker colour.
                let tiers = (head_tall as u32).max(2);
                for t in 0..tiers {
                    let wide = if t + 1 >= tiers { 1.0 } else if t * 3 >= tiers * 2 { 2.0 } else { head_size };
                    let paint = Paint::Bloom(if t % 2 == 0 { 0 } else { 1 });
                    cubes.push(cube_in(&spot, centre, head_foot + t as f32 / 16.0, [wide, 1.0, wide], paint));
                }
            }
            Head::Umbel => {
                cubes.push(cube_in(&spot, centre, head_foot, [head_size, 1.0, head_size], Paint::Bloom(0)));
                // A few florets proud of the plate.
                for f in 0..3u32 {
                    let fb = cell_hash(f as i32, bits as i32, 0x0F10);
                    let c = [
                        centre[0] + ((fb % 3) as f32 - 1.0) / 16.0,
                        centre[1] + (((fb >> 4) % 3) as f32 - 1.0) / 16.0,
                    ];
                    cubes.push(cube_in(&spot, c, head_foot + 1.0 / 16.0, [1.0, 1.0, 1.0], Paint::Bloom(1)));
                }
            }
            Head::Globe => {
                cubes.push(cube_in(&spot, centre, head_foot, [head_size, head_tall - 1.0, head_size], Paint::Bloom(0)));
                cubes.push(cube_in(&spot, centre, head_foot + (head_tall - 1.0) / 16.0, [1.0, 1.0, 1.0], Paint::Bloom(2)));
            }
            Head::Cob => {
                cubes.push(cube_in(&spot, centre, head_foot, [head_size, head_tall, head_size], Paint::Bloom(1)));
                // The bare spike over the cob.
                cubes.push(cube_in(&spot, centre, head_foot + head_tall / 16.0, [1.0, 2.0, 1.0], Paint::Stem));
            }
            Head::Berry => {
                cubes.push(cube_in(&spot, centre, head_foot, [head_size, head_tall, head_size], Paint::Bloom(0)));
            }
        }
    }
    Shape { strips: Vec::new(), cubes, cross: true }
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
    Shape { strips, cubes: Vec::new(), cross: false }
}

/// The shape of a plant of this form, or `None` for a cross.
pub fn shape(cell: [i32; 3], block: BlockId, form: Form, dabs: &Dabs, hanging: Hanging) -> Option<Shape> {
    match form {
        Form::Cross => None,
        Form::Fern(look) => Some(fern(cell, block, look)),
        Form::Clump(look) => {
            let berries = if dabs.blooms == 0 { 0 } else { 4 + (noise(cell, 0xBE77) % 3) as u8 };
            Some(clump(cell, block, look, berries))
        }
        Form::Head(kind) => Some(head(cell, block, kind, dabs.blooms > 0)),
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
/// face, the same from every side), the boxes lit by the faces they are.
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
        // Grown by a hair, for `mesh::BITE`'s reason: a berry on a cube's
        // face shares that face's plane.
        let bite = crate::engine::mesh::BITE;
        let lo = cube.from.map(|c| (c - bite) * T);
        let hi = cube.to.map(|c| (c + bite) * T);
        let (layer, dab, tint) = match cube.paint {
            Paint::Foliage => (art.shape, None, art.tint),
            Paint::Bloom(i) => (art.bloom, Some(art.dabs.bloom[i.min(2)]), 0),
            Paint::Stem => (art.leaves, Some(art.dabs.stem.unwrap_or([0.5, 0.9])), art.tint),
        };
        for (face, corners) in box_faces(lo, hi) {
            // The bottom of a cube standing on the ground is never seen.
            if face == 1 && cube.from[1] <= 0.0 {
                continue;
            }
            let packed = pack_light(sky, block_light, 3, face as u8);
            let base = vertices.len() as u32;
            for corner in corners {
                let uv = dab.unwrap_or_else(|| face_uv(face, corner));
                vertices.push(
                    Vertex::tinted([at[0] + corner[0], at[1] + corner[1], at[2] + corner[2]], [0.0, 0.0], layer, packed, tint)
                        .with_fine_uv(uv),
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
    use primitive_shared::types::{
        BLOCK_BERRY_BUSH, BLOCK_BRACKEN, BLOCK_CATTAIL, BLOCK_CLOUDBERRY, BLOCK_FERN, BLOCK_FIREWEED, BLOCK_HEATHER,
        BLOCK_HOP, BLOCK_HORSETAIL, BLOCK_POPPY, BLOCK_WORMWOOD, BLOCK_YARROW, PLANT_TOP,
    };

    const SHAPED: [BlockId; 11] = [
        BLOCK_FERN,
        BLOCK_BRACKEN | PLANT_TOP,
        BLOCK_FIREWEED | PLANT_TOP,
        BLOCK_CATTAIL | PLANT_TOP,
        BLOCK_YARROW,
        BLOCK_POPPY,
        BLOCK_HORSETAIL,
        BLOCK_CLOUDBERRY,
        BLOCK_HEATHER,
        BLOCK_BERRY_BUSH,
        BLOCK_WORMWOOD,
    ];

    fn flowering() -> Dabs {
        Dabs { bloom: [[0.5, 0.2], [0.4, 0.3], [0.6, 0.3]], blooms: 3, stem: Some([0.5, 0.9]) }
    }

    fn cells() -> impl Iterator<Item = [i32; 3]> {
        (-12..12).flat_map(|x| (-12..12).map(move |z| [x, 40 + (x & 1), z]))
    }

    #[test]
    fn every_shape_stays_inside_the_box_it_is_aimed_at() {
        let hang = Hanging { continues_below: true, cells_above: 1 };
        for block in SHAPED.into_iter().chain([BLOCK_HOP]) {
            for cell in cells() {
                let Some(shape) = shape(cell, block, form(block), &flowering(), hang) else {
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
    fn a_shrub_is_cubes_on_the_ground_and_a_fern_is_fronds_out_of_one_crown() {
        for cell in cells() {
            let bush = shape(cell, BLOCK_HEATHER, form(BLOCK_HEATHER), &Dabs::default(), Hanging::default()).unwrap();
            assert!(bush.cubes.len() >= 5, "a heather of {} cubes", bush.cubes.len());
            assert!(bush.cubes.iter().any(|c| c.from[1] == 0.0), "a heather at {cell:?} floats off its ground");
            assert!(bush.strips.is_empty() && !bush.cross);
            let fern = shape(cell, BLOCK_FERN, form(BLOCK_FERN), &Dabs::default(), Hanging::default()).unwrap();
            assert!(fern.strips.len() >= 18, "a fern of {} pieces", fern.strips.len());
            let middle = spot(cell, BLOCK_FERN).middle;
            // Every frond leaves from the crown: its first piece's foot is
            // close to the middle.
            for frond in fern.strips.chunks(3) {
                let [a, b, ..] = frond[0].corners;
                let foot = [(a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5];
                let off = ((foot[0] - middle[0]).powi(2) + (foot[1] - middle[1]).powi(2)).sqrt();
                assert!(off < 0.05, "a frond of the fern at {cell:?} starts {off} from its crown");
            }
        }
    }

    #[test]
    fn a_picked_bush_grows_no_berries_and_a_flower_out_of_bloom_no_head() {
        let cell = [3, 40, -5];
        let bare = shape(cell, BLOCK_BERRY_BUSH, form(BLOCK_BERRY_BUSH), &Dabs::default(), Hanging::default()).unwrap();
        assert!(bare.cubes.iter().all(|c| c.paint == Paint::Foliage));
        let ripe = shape(cell, BLOCK_BERRY_BUSH, form(BLOCK_BERRY_BUSH), &flowering(), Hanging::default()).unwrap();
        assert!(ripe.cubes.iter().any(|c| matches!(c.paint, Paint::Bloom(_))));
        let leaves = shape(cell, BLOCK_POPPY, form(BLOCK_POPPY), &Dabs::default(), Hanging::default()).unwrap();
        assert!(leaves.cubes.iter().all(|c| c.paint == Paint::Stem), "a poppy with no flower drew a head");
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

    #[test]
    fn a_flower_is_read_off_its_petals_and_a_berry_off_its_fruit() {
        let mut picture = image::RgbaImage::new(16, 16);
        // A green stalk, a red flower, a brown twig.
        for y in 4..16 {
            picture.put_pixel(8, y, image::Rgba([60, 140, 50, 255]));
        }
        picture.put_pixel(7, 2, image::Rgba([230, 40, 30, 255]));
        picture.put_pixel(4, 9, image::Rgba([86, 66, 42, 255]));
        let flower = Dabs::read(&picture, &picture, false);
        assert_eq!(flower.blooms, 2, "the flower read {flower:?}");
        let fruit = Dabs::read(&picture, &picture, true);
        assert_eq!(fruit.blooms, 1, "a twig was read as a berry: {fruit:?}");
        assert_eq!(fruit.bloom[0], [7.5 / 16.0, 2.5 / 16.0]);
        assert!(fruit.stem.is_some());
    }
}
