//! The night sky of one world: which stars there are, how bright, what
//! colour, where the milky band runs, and how the whole sphere stands over a
//! player at a latitude.
//!
//! "Сделай привязку звёзд на небе к зерну мира." The stars used to be a hash
//! of the cell a direction fell in, so every world had the same sky -- a
//! player who started a second world looked up at the first one's stars. Now
//! the sky is a pure function of the world's seed ([`StarField::generate`]):
//! two players of one world see one sky, and two worlds never share one.
//!
//! ## A picture made once, not a hash taken per pixel
//!
//! Three ways were weighed:
//!
//! * **Keep the per-pixel hash and mix the seed into it.** Cheapest to write,
//!   and it can only ever say "is there a star in this cell": no figures a
//!   player could learn, no band, no colours that are a property of a star
//!   rather than of a pixel -- and the seed-specific part would be invisible
//!   in a test, which could only compare hashes.
//! * **A list of stars in a uniform buffer, walked per pixel.** Exact, and
//!   a loop over hundreds of entries on every pixel of the sky pass, which is
//!   the one pass in the game its own comments call the most expensive.
//! * **A picture of the whole sphere, made on the processor when a world is
//!   joined** (chosen). Six faces of a cube, one texel a star cell, the band
//!   in the alpha channel; the sky shader takes one `textureLoad` where it
//!   used to take two hashes, and only at night (`fs_sky`). Everything about
//!   the sky -- figures, magnitudes, colours, the band's course -- is decided
//!   here in Rust, where a test can hold it to the seed.
//!
//! What it costs is memory: 301 x 301 x 6 texels, two megabytes, once.
//!
//! ## Where the sky stands
//!
//! The stars turn about the celestial pole once a day, in the same sense as
//! the sun (`Sky::sun_direction`): up in the east, down in the west. They
//! also gain one turn a year on the sun, so the night sky of a summer is not
//! the night sky of a winter -- a figure that is overhead at midnight in
//! spring is in the evening sky by summer. And the pole stands at the
//! player's latitude ([`sky_frame`]): on the horizon at the equator, overhead
//! at the north pole, under the ground south of the equator, where the sky
//! turns about a point due south instead.
//!
//! **The sun's circle does not tilt with the latitude, on purpose.** The sun
//! is the light of the whole world -- the daylight curve, the shadows, the
//! dusk -- and every one of those is tuned to the circle it has. Tilting it
//! would make a polar world a world of low sun all day and nights that do not
//! end, which is a different game rather than a better sky. The stars carry
//! the latitude because nothing else depends on them, and because they are
//! what a player navigates by at night (`logic::bearing`).

use glam::{Mat3, Vec3};
use std::f32::consts::TAU;

/// How many cells across half a face of the sky is. **Must equal the grid
/// the sky shader reads** (`STAR_GRID` in the game's `sky.wgsl`, which is
/// still the game's: its test `the_star_grid_is_the_shader_s_grid` reads
/// the number out of the shader and holds it to this one).
pub const STAR_GRID: u32 = 150;

/// Cells across one face. The shader takes `floor(uv * grid + 0.5)`, half a
/// cell off the plain floor, so that the middle of a face -- where the pole
/// is -- is the middle of a cell. A pole star on the corner of four cells
/// would be a square swinging round its corner every night; on the middle
/// of one it turns in place. The shift costs one row and one column.
pub const FACE_CELLS: u32 = 2 * STAR_GRID + 1;

/// The cube's six faces, in the order `star_cell` numbers them.
pub const FACES: u32 = 6;

/// The north celestial pole, in the sky's own frame. At latitude nought and
/// hour nought the sky's frame is the world's, and north is -z
/// (`map_screen::heading`).
pub const POLE: Vec3 = Vec3::new(0.0, 0.0, -1.0);

/// How bright the stars of the field can be, faintest first, in linear light
/// added to the sky. Five steps and no more: a hard-edged square with a
/// smooth range of brightness reads as noise, and five is what an eye sorts
/// stars into without counting -- the old magnitudes were six, and the sixth
/// was the ones nobody could see.
const LEVELS: [f32; 5] = [0.13, 0.22, 0.34, 0.52, 0.74];

/// How the field is shared out among [`LEVELS`]: most stars faint, a few
/// bright. The real sky's counts rise about two and a half times a
/// magnitude; this rises a little slower, because a faint star here is a
/// whole cell, and a sky of them is a grey sheet.
const LEVEL_SHARE: [f32; 5] = [0.42, 0.28, 0.17, 0.09, 0.04];

/// Stars scattered evenly over the sphere. Nearly the old field's density
/// (one cell in about a hundred and eighteen) -- the night was not too empty
/// or too full, it was the same in every world.
const FIELD_STARS: u32 = 4300;

/// Faint stars crowded into the band on top of the even field, which is
/// what a milky band is from close up: not a glow but more stars than
/// anywhere else.
const BAND_STARS: u32 = 2200;

/// How many figures of bright stars a sky carries besides the one round
/// the pole.
const FIGURES: usize = 6;

/// A star of the generated sky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Star {
    /// Where it is on the sky's sphere, unit length, in the sky's frame.
    pub dir: Vec3,
    /// Its colour times its brightness, linear, added to the sky.
    pub light: [f32; 3],
    /// Drawn as a cross of five cells rather than one: the stars of the
    /// figures and the pole star. See [`ARM`].
    pub big: bool,
}

/// How bright a big star's four arms are, as a share of its middle.
///
/// **Why the figures are drawn bigger and not only brighter.** A star is
/// one cell, three or four pixels across at the sizes people play at, and
/// the first pictures of a seeded sky had its figures at full white among
/// field stars at a third of it -- and no figure could be picked out: at
/// that size the eye reads a dot's size long before its brightness. A
/// cross of five cells is how pixel art has always drawn a bright star, and
/// it is what makes a W or a long cross a shape on the screen.
const ARM: f32 = 0.5;

/// The whole sky of one seed: the stars, the figures they are drawn into,
/// and the picture the shader reads.
pub struct StarField {
    /// Every star, figures first. This and the next two are the sky
    /// described rather than painted: the game only uploads `texels`, and
    /// the tests that hold the sky to its seed read these.
    #[cfg_attr(not(test), allow(dead_code))]
    pub stars: Vec<Star>,
    /// Which of `stars` make up each figure; the first is the one round the
    /// pole, whose two end stars point at it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub figures: Vec<Vec<usize>>,
    /// The plane the milky band runs along, as its normal.
    #[cfg_attr(not(test), allow(dead_code))]
    pub band_normal: Vec3,
    /// `FACES` layers of `FACE_CELLS` squared texels, RGBA8: the star's
    /// light in rgb and the band in alpha.
    pub texels: Vec<u8>,
}

/// splitmix64: small, fast, and the same on every machine, which is the one
/// property a sky shared between players needs. Not `rand`, whose streams
/// are allowed to change between versions -- a library upgrade would move
/// every star of every world.
struct Rng(u64);

impl Rng {
    fn new(seed: u32) -> Self {
        // A constant mixed in so seed 0 is not the all-zero state, and so
        // these stars are not correlated with anything else seeded from the
        // same number.
        Self(u64::from(seed) ^ 0x5DEE_CE66_D1CE_57A2)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 0..1.
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A direction, even over the sphere.
    fn direction(&mut self) -> Vec3 {
        let z = self.unit() * 2.0 - 1.0;
        let phi = self.unit() * TAU;
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * phi.cos(), r * phi.sin(), z)
    }

    fn level(&mut self) -> usize {
        let mut roll = self.unit();
        for (i, share) in LEVEL_SHARE.iter().enumerate() {
            if roll < *share {
                return i;
            }
            roll -= share;
        }
        LEVELS.len() - 1
    }

    /// A temperature class of [`CLASSES`], by the shares the naked-eye sky
    /// has them in.
    fn class(&mut self) -> usize {
        let mut roll = self.unit();
        for (i, (_, share)) in CLASSES.iter().enumerate() {
            if roll < *share {
                return i;
            }
            roll -= share;
        }
        CLASSES.len() - 1
    }
}

/// **A star's colour is its temperature**, the owner's "звёздам разные
/// цвета добавь": the six classes an eye can tell apart, hottest first --
/// blue-white, white, yellow-white, yellow, orange, red -- as multipliers of
/// the star's brightness with the brightest channel at one, so a star's
/// level (`LEVELS`) is still its brightest channel and `STAR_WASH` in the
/// shader still reads the same number. The second number is how many of a
/// sky's stars are of the class: the naked-eye sky's mix, with its many
/// orange giants and its few blue ones, not the galaxy's, which is nearly
/// all red dwarfs nobody can see.
///
/// No green and no violet: a star has neither, and a saturated green-blue
/// dot reads as a firefly.
///
/// **The colours there were before were five pale tints, and only a bright
/// star could have one -- and then only one in two.** In a picture at three
/// times the size the coloured ones were still white to the eye: the palest
/// was nine levels of 255 off white. These are the colours a temperature
/// *is* at full strength, and [`seen_colour`] takes them back toward white
/// for a faint star, which is what an eye does.
const CLASSES: [([f32; 3], f32); 6] = [
    // B, blue-white: Rigel, Spica.
    ([0.56, 0.69, 1.0], 0.10),
    // A, white with blue in it: Vega, Sirius.
    ([0.80, 0.87, 1.0], 0.22),
    // F, yellow-white: Procyon, the pole star.
    ([1.0, 0.96, 0.86], 0.20),
    // G, yellow: the sun's own class.
    ([1.0, 0.86, 0.62], 0.16),
    // K, orange: Arcturus, Aldebaran.
    ([1.0, 0.66, 0.38], 0.20),
    // M, red: Betelgeuse, Antares.
    ([1.0, 0.47, 0.27], 0.12),
];

/// The classes by name, for the stars every world places on purpose.
const CLASS_A: usize = 1;
const CLASS_F: usize = 2;
const CLASS_K: usize = 4;

/// **The colour an eye sees of a star of `class` as bright as `level`**:
/// the class's colour taken toward white the fainter the star is. Colour
/// vision needs light; a faint star is seen with the rods and is white
/// whatever it is, and only the bright ones show what they are. The
/// field's faintest step keeps about a tenth of its colour, and from its
/// fourth step up a star keeps all of it.
pub fn seen_colour(class: usize, level: f32) -> [f32; 3] {
    let t = smoothstep(0.12, 0.50, level);
    let keep = 0.10 + 0.90 * t;
    CLASSES[class.min(CLASSES.len() - 1)].0.map(|c| (1.0 + (c - 1.0) * keep) * level)
}

/// **The milky band: the galaxy seen from inside it**, the owner's "мне не
/// нравится полоса млечного пути, она выглядит как молочный след".
///
/// It was a smooth glow -- a Gaussian across a great circle, brighter toward
/// a core, clumped by three crossed sine waves -- painted in four flat steps
/// a block of three cells at a time. The steps were meant as pixel-art
/// cloud; what a player saw was a pale smear with a wobble in it, the one
/// thing on a night sky that is not made of points.
///
/// What it is now, a property at a time:
///
/// * **Grain, not glow.** Each cell of the band is a few faint stars too
///   faint to tell apart, drawn by chance from how dense the band is there
///   ([`band_cell`]): two neighbouring cells of one density differ, and the
///   band is a powder of uneven points over a faint floor. A sky painted
///   from a smooth function is a gradient however it is quantised.
/// * **A centre.** Wider and brighter toward the core's side, with a swell
///   of its own round the core, and thin and faint across the sky from it.
/// * **Dust.** A rift along the band's middle, off its line by a meander of
///   noise and broken into lengths, darkest toward the core where there is
///   most light for it to stand in front of; and lanes and patches of dust
///   over the bright parts.
/// * **Ragged edges.** The width is noise along the band, so its edge is
///   clouds and inlets and not a ruled line.
/// * **Noise, not waves.** Every irregularity is value noise of the sphere
///   ([`fbm`]) -- a sine wave was the wobble the owner saw, a regular thing
///   in a sky that has none.
///
/// Its colour and how faint it is are the shader's (`BAND_LIGHT` in
/// sky.wgsl); its alpha here is only how much of it is in a cell.
///
/// Rejected: **the band as thousands more stars in the field.** At one star
/// a cell the faintest step (`LEVELS[0]`) is already several times the
/// brightest the band may be, and a band of field-bright stars is a sky
/// with a white road in it. It has to be light no star uses, which is what
/// the alpha channel holds.
struct Band {
    normal: Vec3,
    e1: Vec3,
    e2: Vec3,
    /// Where along the band, as an angle from `e1` toward `e2`, the core is.
    core: f32,
    /// Where the noise is read, so two worlds' bands are not torn alike.
    clump_at: Vec3,
}

/// Smooth value noise of space, 0..1: a hash at the corners of the unit
/// cube a point is in, blended with a smoothstep. A pure function of its
/// arguments, as everything in a shared sky must be.
fn value_noise(p: Vec3) -> f32 {
    let corner = |x: i32, y: i32, z: i32| -> f32 {
        let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ (z as u32).wrapping_mul(0xCB1A_B31F);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297A_2D39);
        h ^= h >> 15;
        (h >> 8) as f32 / (1u32 << 24) as f32
    };
    let base = p.floor();
    let f = p - base;
    let w = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let (x, y, z) = (base.x as i32, base.y as i32, base.z as i32);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(corner(x, y, z), corner(x + 1, y, z), w.x);
    let x10 = lerp(corner(x, y + 1, z), corner(x + 1, y + 1, z), w.x);
    let x01 = lerp(corner(x, y, z + 1), corner(x + 1, y, z + 1), w.x);
    let x11 = lerp(corner(x, y + 1, z + 1), corner(x + 1, y + 1, z + 1), w.x);
    lerp(lerp(x00, x10, w.y), lerp(x01, x11, w.y), w.z)
}

/// Octaves of [`value_noise`], each about twice as fine and half as strong,
/// 0..1 with its middle near a half.
fn fbm(p: Vec3, octaves: u32) -> f32 {
    let (mut sum, mut weight, mut total, mut at) = (0.0, 1.0, 0.0, p);
    for _ in 0..octaves {
        sum += value_noise(at) * weight;
        total += weight;
        weight *= 0.5;
        // Turned as well as doubled, so the octaves' lattices never line up
        // into the rows a lattice shows when it is only scaled.
        at = Vec3::new(at.y * 1.6 + at.z * 1.2, at.z * 1.6 - at.x * 1.2, at.x * 1.6 + at.y * 1.2) + Vec3::splat(17.3);
    }
    sum / total
}

fn smoothstep(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Band {
    /// The same four draws the band always took, so that every star after
    /// it in the stream -- every figure and field star of every world --
    /// stands where it stood before the band was redrawn.
    fn new(rng: &mut Rng) -> Self {
        let normal = rng.direction();
        let e1 = normal.any_orthonormal_vector();
        let e2 = normal.cross(e1);
        Self { normal, e1, e2, core: rng.unit() * TAU, clump_at: rng.direction() * 37.0 }
    }

    /// How dense the band's unresolved stars are in direction `d`, about
    /// 0..1: the smooth part, before a cell's grain (`band_cell`).
    fn glow(&self, d: Vec3) -> f32 {
        let p = d * 3.0 + self.clump_at;
        let across = d.dot(self.normal);
        let along = d.dot(self.e2).atan2(d.dot(self.e1));
        // How far round from the core, -pi..pi.
        let from_core = (along - self.core + TAU * 1.5).rem_euclid(TAU) - TAU * 0.5;
        let toward_core = 0.5 + 0.5 * from_core.cos();
        let bulge = (-(from_core / 0.55).powi(2)).exp();
        // The middle wanders off the great circle a little, by noise.
        let middle = (fbm(p * 0.7 + Vec3::splat(5.1), 3) - 0.5) * 0.06;
        let off = across - middle;
        // Ragged edges: the width is noise along the band.
        let ragged = 0.55 + 0.9 * fbm(p * 1.3 + Vec3::splat(11.7), 4);
        let width = (0.060 + 0.045 * toward_core + 0.050 * bulge) * ragged;
        let mut glow = (-(off / width).powi(2)).exp() * (0.22 + 0.48 * toward_core);
        // The swell round the core, a little thicker than the band.
        glow += bulge * (-(off / (width * 1.5)).powi(2)).exp() * 0.55;
        // Star clouds: the bright parts are lumps of brighter and dimmer.
        glow *= 0.45 + 1.1 * fbm(p * 2.4 + Vec3::splat(23.9), 4);
        // The rift: a dark lane just off the middle, broken into lengths,
        // darkest where the band is brightest.
        let rift_at = middle + 0.010 + (fbm(p * 1.9 + Vec3::splat(31.3), 3) - 0.5) * 0.03;
        let rift = (-((across - rift_at) / (0.016 + 0.014 * toward_core)).powi(2)).exp();
        let broken = smoothstep(0.38, 0.62, fbm(p * 1.1 + Vec3::splat(41.0), 3));
        glow *= 1.0 - 0.88 * rift * broken * (0.35 + 0.65 * toward_core);
        // Dust lanes and patches over the rest of the bright band.
        let dust = smoothstep(0.50, 0.68, fbm(p * 4.2 + Vec3::splat(53.7), 4));
        glow *= 1.0 - 0.75 * dust * (-(off / (width * 1.4)).powi(2)).exp();
        glow.max(0.0)
    }
}

/// **How much band there is in one cell**, 0..1: the density [`Band::glow`]
/// gives, shared out as faint stars too small to see apart. A floor of a
/// fifth of the density is the light of the ones fainter still; on it,
/// three chances at a speck, each likelier the denser the band and each of
/// its own brightness. `roll` is the cell's own four draws.
fn band_cell(density: f32, roll: [f32; 4]) -> f32 {
    if density < 0.02 {
        return 0.0;
    }
    let chance = (density * 0.8).min(0.9);
    let mut light = density * 0.2;
    for (i, &r) in roll[..3].iter().enumerate() {
        if r < chance {
            let speck = 0.15 + 0.35 * ((roll[3] * (i as f32 + 1.0) * 7.31).fract());
            light += speck * (0.5 + 0.5 * density.min(1.0));
        }
    }
    light.min(1.0)
}

/// The shapes the bright figures are drawn from, in radians on the sky
/// around the figure's middle. Recognisable rather than random: a player
/// who sees a W or a long cross on two nights in a row has learnt a
/// figure, and a scatter of bright stars is something nobody learns. Each
/// world turns, sizes and places them for itself, and picks which ones.
const SHAPES: [&[(f32, f32)]; 6] = [
    // A W.
    &[(-0.18, 0.03), (-0.09, -0.05), (0.0, 0.02), (0.08, -0.06), (0.17, 0.04)],
    // Shoulders, a belt of three, and feet.
    &[(-0.12, 0.18), (0.13, 0.20), (-0.04, 0.0), (0.0, 0.01), (0.04, 0.02), (-0.14, -0.20), (0.12, -0.19)],
    // A long cross.
    &[(0.0, 0.21), (0.0, 0.07), (0.0, -0.05), (0.0, -0.20), (-0.13, 0.05), (0.13, 0.09)],
    // A hook.
    &[(0.20, 0.15), (0.12, 0.10), (0.06, 0.02), (0.03, -0.08), (0.05, -0.17), (0.12, -0.22), (0.19, -0.20)],
    // A sickle with a tail.
    &[(0.0, 0.0), (0.05, 0.08), (0.03, 0.16), (-0.04, 0.19), (-0.09, 0.15), (0.20, 0.02), (0.25, 0.10)],
    // A kite.
    &[(0.0, 0.16), (0.07, 0.03), (0.0, -0.11), (-0.07, 0.03), (0.0, -0.24)],
];

/// The figure round the pole, in radians out from the pole: a bowl and a
/// handle, the bowl's far side (the first two points) lying on one line
/// with the pole. The two stars that say where north is when the pole star
/// itself is behind a cloud.
const POINTER: &[(f32, f32)] = &[(0.40, 0.0), (0.53, 0.0), (0.54, 0.13), (0.42, 0.14), (0.43, 0.25), (0.46, 0.34), (0.53, 0.43)];

/// The point `offset` radians from `centre` on the sphere, with the offset
/// measured along `e1` and `e2`: the exponential map, so a figure is the
/// same shape wherever it is put.
fn on_sphere(centre: Vec3, e1: Vec3, e2: Vec3, offset: (f32, f32)) -> Vec3 {
    let length = (offset.0 * offset.0 + offset.1 * offset.1).sqrt();
    if length < 1e-6 {
        return centre;
    }
    let toward = (e1 * offset.0 + e2 * offset.1) / length;
    (centre * length.cos() + toward * length.sin()).normalize()
}

/// The face, column and row of the cell a direction falls in -- the same
/// arithmetic as `star_cell` in `sky.wgsl`, including which face wins a tie.
pub fn cell_of(dir: Vec3) -> (u32, u32, u32) {
    let a = dir.abs();
    let (u, v, face) = if a.x >= a.y && a.x >= a.z {
        (dir.y / a.x.max(1e-6), dir.z / a.x.max(1e-6), if dir.x > 0.0 { 0 } else { 1 })
    } else if a.y >= a.z {
        (dir.x / a.y.max(1e-6), dir.z / a.y.max(1e-6), if dir.y > 0.0 { 2 } else { 3 })
    } else {
        (dir.x / a.z.max(1e-6), dir.y / a.z.max(1e-6), if dir.z > 0.0 { 4 } else { 5 })
    };
    let index = |c: f32| ((c * STAR_GRID as f32 + 0.5).floor() as i32 + STAR_GRID as i32).clamp(0, FACE_CELLS as i32 - 1) as u32;
    (face, index(u), index(v))
}

/// The direction through the middle of a cell, the inverse of [`cell_of`].
fn cell_centre(face: u32, column: u32, row: u32) -> Vec3 {
    let u = (column as f32 - STAR_GRID as f32) / STAR_GRID as f32;
    let v = (row as f32 - STAR_GRID as f32) / STAR_GRID as f32;
    match face {
        0 => Vec3::new(1.0, u, v),
        1 => Vec3::new(-1.0, u, v),
        2 => Vec3::new(u, 1.0, v),
        3 => Vec3::new(u, -1.0, v),
        4 => Vec3::new(u, v, 1.0),
        _ => Vec3::new(u, v, -1.0),
    }
    .normalize()
}

impl StarField {
    /// The sky of `seed`. A pure function of it: the same seed gives the
    /// same texels on every machine, and that is the whole contract.
    pub fn generate(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        // **The colours from a stream of their own.** The main stream places
        // every star; had the classes been drawn from it, the new colours
        // would have moved every figure of every world a player already
        // knows. The draws the old tints took from it are still taken
        // (`_kept` below) for the same reason.
        let mut colours = Rng::new(seed ^ 0x0C01_0025);
        let band = Band::new(&mut rng);
        let mut stars = Vec::new();
        let mut figures = Vec::new();

        // The pole star, which every world has because it is where the
        // pole is: yellow-white, as the real one is, and bright but not the
        // brightest.
        stars.push(Star { dir: POLE, light: seen_colour(CLASS_F, 0.85), big: true });

        // The pointer, turned to a bearing of this world's own round the
        // pole.
        let turn = rng.unit() * TAU;
        let (e1, e2) = {
            let a = Vec3::X;
            let b = POLE.cross(a);
            ((a * turn.cos() + b * turn.sin()).normalize(), POLE.cross(a * turn.cos() + b * turn.sin()).normalize())
        };
        let mut pointer = Vec::new();
        for (i, offset) in POINTER.iter().enumerate() {
            let dir = on_sphere(POLE, e1, e2, *offset);
            let level = if i < 2 { 0.95 } else { 0.70 + rng.unit() * 0.15 };
            pointer.push(stars.len());
            // The first pointer orange, as the Plough's is; the rest white.
            stars.push(Star { dir, light: seen_colour(if i == 0 { CLASS_K } else { CLASS_A }, level), big: true });
        }
        figures.push(pointer);

        // The other figures: shapes in this world's choice and order, each
        // placed well off the pole and well apart, so no two are read as one.
        let mut order: Vec<usize> = (0..SHAPES.len()).collect();
        for i in (1..order.len()).rev() {
            let j = (rng.next() % (i as u64 + 1)) as usize;
            order.swap(i, j);
        }
        let mut centres: Vec<Vec3> = vec![POLE];
        for &shape in order.iter().cycle().take(FIGURES) {
            let mut centre = rng.direction();
            for _ in 0..64 {
                if centres.iter().all(|c| c.dot(centre) < 0.80) {
                    break;
                }
                centre = rng.direction();
            }
            centres.push(centre);
            let e1 = centre.any_orthonormal_vector();
            let e2 = centre.cross(e1);
            let (turn, scale) = (rng.unit() * TAU, 0.85 + rng.unit() * 0.5);
            let (c, s) = (turn.cos(), turn.sin());
            // One star of each figure is its brightest, and coloured.
            let lead = (rng.next() % SHAPES[shape].len() as u64) as usize;
            let _kept = rng.next();
            // The brightest is never white: blue-white, or orange, or red --
            // a figure's lead star is how a player tells two figures apart.
            let lead_class = [0, CLASS_K, 5][(colours.next() % 3) as usize];
            let mut figure = Vec::new();
            for (i, &(x, y)) in SHAPES[shape].iter().enumerate() {
                let jitter = ((rng.unit() - 0.5) * 0.012, (rng.unit() - 0.5) * 0.012);
                let offset = ((x * c - y * s) * scale + jitter.0, (x * s + y * c) * scale + jitter.1);
                let dir = on_sphere(centre, e1, e2, offset);
                let light = if i == lead {
                    seen_colour(lead_class, 1.0)
                } else {
                    let level = 0.62 + rng.unit() * 0.2;
                    let _kept = rng.next();
                    seen_colour(colours.class(), level)
                };
                figure.push(stars.len());
                stars.push(Star { dir, light, big: true });
            }
            figures.push(figure);
        }

        // The field, evenly, then the faint crowd in the band.
        for _ in 0..FIELD_STARS {
            let dir = rng.direction();
            let level = rng.level();
            // The old tint's draws, taken and dropped: see `colours`.
            if level >= 3 && rng.unit() < 0.45 {
                let _kept = rng.next();
            }
            // Every star has a class; how much of it shows is its
            // brightness's (`seen_colour`).
            stars.push(Star { dir, light: seen_colour(colours.class(), LEVELS[level]), big: false });
        }
        let mut crowded = 0;
        while crowded < BAND_STARS {
            let dir = rng.direction();
            if rng.unit() < band.glow(dir) {
                let level = if rng.unit() < 0.7 { 0 } else { 1 };
                stars.push(Star { dir, light: seen_colour(colours.class(), LEVELS[level]), big: false });
                crowded += 1;
            }
        }

        let texels = paint(&stars, &band, &mut colours);
        Self { stars, figures, band_normal: band.normal, texels }
    }
}

/// The picture: every star into its cell, the brighter of two winning a
/// cell they share, and the band into alpha, a cell at a time with each
/// cell's grain drawn from `colours` (the stream that places nothing).
fn paint(stars: &[Star], band: &Band, colours: &mut Rng) -> Vec<u8> {
    let side = FACE_CELLS as usize;
    let mut texels = vec![0u8; side * side * FACES as usize * 4];
    let at = |face: u32, column: u32, row: u32| ((face as usize * side + row as usize) * side + column as usize) * 4;
    // The band first, so the stars' loop below never has to think about it.
    // **A cell at a time**, where it used to be a block of nine in four flat
    // steps: see `Band` for what that looked like.
    for face in 0..FACES {
        for row in 0..FACE_CELLS {
            for column in 0..FACE_CELLS {
                let roll = [colours.unit(), colours.unit(), colours.unit(), colours.unit()];
                let light = band_cell(band.glow(cell_centre(face, column, row)), roll);
                texels[at(face, column, row) + 3] = (light * 255.0).round() as u8;
            }
        }
    }
    let lead = |b: &[u8]| b.iter().copied().max().unwrap_or(0);
    let mut put = |face: u32, column: u32, row: u32, light: [f32; 3]| {
        let i = at(face, column, row);
        let bytes = light.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        if lead(&bytes) > lead(&texels[i..i + 3]) {
            texels[i..i + 3].copy_from_slice(&bytes);
        }
    };
    for star in stars {
        let (face, column, row) = cell_of(star.dir);
        put(face, column, row, star.light);
        if star.big {
            // The arms stay on the star's own face; at a face's edge one
            // goes missing, which is a few stars in a whole sky.
            let arm = star.light.map(|c| c * ARM);
            for (dc, dr) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let (c, r) = (column as i32 + dc, row as i32 + dr);
                if (0..FACE_CELLS as i32).contains(&c) && (0..FACE_CELLS as i32).contains(&r) {
                    put(face, c as u32, r as u32, arm);
                }
            }
        }
    }
    texels
}

/// How far round the sky has turned, in turns: one a day with the sun
/// (`time_of_day`, 0..1), plus one a year on it (`year`, how much of the
/// year has gone, 0..1).
///
/// **The year comes in as a share, not as a day count.** How long a year
/// is, and which day of it a world is on, is the game's calendar; the sky
/// only needs to know how far round it has come. When this lived in the
/// game it read the calendar itself, and the game still does exactly
/// that before calling here (its `stars::sky_turn`), with the same
/// division in the same order, so a star stands on the same pixel.
pub fn sky_turn(time_of_day: f32, year: f32) -> f32 {
    time_of_day + year
}

/// The rotation that takes a direction in the world to the same direction
/// in the sky's frame, at this hour, day and latitude: what the shader
/// multiplies a pixel's direction by before looking up its cell.
///
/// The world is the sky turned by the hour about the pole (the sun's own
/// sense of turning, about +z), and then tipped about the east-west axis
/// until the pole is `latitude` degrees up from due north. This is the
/// inverse of that.
///
/// **The stars used to turn the other way.** The shader multiplied the
/// direction by the hour's rotation rather than its inverse, so the sun
/// went down in the west while the stars went down in the east -- a sky
/// nobody could have navigated by, which the bearing hint asks them to.
pub fn sky_frame(time_of_day: f32, year: f32, latitude_degrees: f32) -> Mat3 {
    let turn = sky_turn(time_of_day, year) * TAU;
    Mat3::from_rotation_z(-turn) * Mat3::from_rotation_x(-latitude_degrees.clamp(-90.0, 90.0).to_radians())
}

/// Where a direction of the sky's frame is in the world: the inverse of
/// [`sky_frame`], which is its transpose. Public for a game's tests, which
/// hold its own sun to these stars.
pub fn to_world(frame: Mat3, sky_dir: Vec3) -> Vec3 {
    frame.transpose() * sky_dir
}

/// **Shooting stars**, the owner's "редкие падающие кометы": how many a
/// game hour of dark sky has, on average. Two: a night of nine game hours
/// holds about eighteen, of which a player looking one way sees a third --
/// a few a night, each one a thing noticed and not weather.
///
/// Counted in the game's hours and not the wall's, so a world with a short
/// day has them as often per night as one with a long day; how long one
/// takes to fall is the wall's (`METEOR_SECONDS`), because a streak is
/// something an eye follows, whatever the world's clock does.
pub const METEORS_PER_HOUR: f64 = 2.0;

/// How long a shooting star takes to cross its arc, in seconds of the
/// wall: from the first number to the second, by chance. Under a second, as
/// the real ones are; any longer and it reads as something flying.
pub const METEOR_SECONDS: (f64, f64) = (0.45, 0.9);

/// The wall's seconds a slot of the clock is: each slot holds at most one
/// shooting star, at a time within it chosen by chance. Short against the
/// average gap (thirty-seven seconds at the default day) so that two in a
/// row a few seconds apart can happen, as they do.
const METEOR_SLOT: f64 = 6.0;

/// A shooting star now in the sky: which one (the shader draws its path
/// from this number, `meteor_light` in the game's sky.wgsl) and how far
/// through its fall it is, 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meteor {
    pub id: u32,
    pub progress: f32,
}

/// **The shooting star falling at `world_days`, if one is**, on a clock
/// whose day is `day_seconds` long: a pure function of the world's clock.
///
/// **Shared without a message.** The clock is the server's and every client
/// holds it to the same frame (`SkyClock`), so two players standing side by
/// side see the same star cross the same stars at the same moment. Rejected:
/// a star announced by the server, which is a message, a protocol bump and a
/// server tick's latency for something no rule of the world depends on; and
/// a star of each client's own dice, which is cheapest of all and two
/// players who cannot point one out to each other.
///
/// Says nothing of whether it can be seen -- day, cloud and twilight are
/// the sky's to judge (`Sky::meteor` in the game), and the shader's.
pub fn meteor_at(world_days: f64, day_seconds: f64) -> Option<Meteor> {
    let seconds = world_days * day_seconds.max(1.0);
    let slot = (seconds / METEOR_SLOT).floor();
    let mut rng = Rng::new((slot as i64 as u64 ^ 0x6D45_7E0F) as u32 ^ ((slot as i64 as u64 >> 32) as u32).wrapping_mul(0x9E37_79B9));
    // The chance a slot holds one, so the average is `METEORS_PER_HOUR`.
    let chance = METEORS_PER_HOUR * METEOR_SLOT / (day_seconds.max(1.0) / 24.0);
    if f64::from(rng.unit()) >= chance {
        return None;
    }
    let length = METEOR_SECONDS.0 + (METEOR_SECONDS.1 - METEOR_SECONDS.0) * f64::from(rng.unit());
    let start = (METEOR_SLOT - length) * f64::from(rng.unit());
    let into = seconds - slot * METEOR_SLOT - start;
    (0.0..length).contains(&into).then(|| Meteor {
        // Low bits only: the shader hashes it as an `f32`, which holds a
        // whole number exactly up to 2^24.
        id: (slot as i64).rem_euclid(1 << 20) as u32,
        progress: ((into / length) as f32).max(1e-4),
    })
}

#[cfg(test)]
#[path = "stars_tests.rs"]
mod tests;
