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

/// How many cells across half a face of the sky is. **Must equal
/// `STAR_GRID` in `sky.wgsl`**, which `the_star_grid_is_the_shader_s_grid`
/// reads out of the shader to hold the two together.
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
}

/// The colours a star is allowed, as multipliers of its brightness: white,
/// blue-white, straw, orange and a deep orange. Pale on purpose -- a star is
/// a coloured *white*, and a saturated green-blue dot reads as a firefly.
const TINTS: [[f32; 3]; 5] = [
    [1.0, 1.0, 1.0],
    [0.78, 0.87, 1.0],
    [1.0, 0.94, 0.78],
    [1.0, 0.80, 0.58],
    [1.0, 0.66, 0.48],
];

/// The milky band: a great circle of the sky, wider and brighter toward a
/// core on one side of it, with a dark lane down the core's middle.
struct Band {
    normal: Vec3,
    e1: Vec3,
    e2: Vec3,
    /// Where along the band, as an angle from `e1` toward `e2`, the core is.
    core: f32,
    /// Where the clumping field is read, so two worlds' bands are not
    /// clumped alike.
    clump_at: Vec3,
}

impl Band {
    fn new(rng: &mut Rng) -> Self {
        let normal = rng.direction();
        let e1 = normal.any_orthonormal_vector();
        let e2 = normal.cross(e1);
        Self { normal, e1, e2, core: rng.unit() * TAU, clump_at: rng.direction() * 37.0 }
    }

    /// How bright the band is in direction `d`, about 0..1.
    fn glow(&self, d: Vec3) -> f32 {
        let across = d.dot(self.normal);
        let along = d.dot(self.e2).atan2(d.dot(self.e1));
        let toward_core = 0.5 + 0.5 * (along - self.core).cos();
        // Twice as wide at the core as across from it: the bulge.
        let width = 0.11 + 0.11 * toward_core;
        let mut glow = (-(across / width).powi(2)).exp() * (0.3 + 0.7 * toward_core);
        // The dark lane: narrow, a little off the middle, and only where
        // the band is bright enough for something to be missing from it.
        let lane = (-((across - 0.03) / 0.035).powi(2)).exp() * toward_core * toward_core;
        glow *= 1.0 - 0.75 * lane;
        // Clumps: three crossed waves, so the band is a chain of clouds and
        // not a smooth ribbon.
        let p = d * 6.0 + self.clump_at;
        let clump = ((p.x + 1.9 * (p.y * 0.83).sin()).sin() * (p.z * 1.1 + 1.6 * (p.x * 0.61).sin()).cos()
            + (p.y * 1.37 + 1.3 * (p.z * 0.7).sin()).sin())
            * 0.25
            + 0.5;
        glow * (0.45 + 0.75 * clump)
    }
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

/// How many cells square one patch of the band is. Three: the band is drawn
/// in blocks of nine stars' room, so it reads as pixel-art cloud the size of
/// the sky's other pixels -- the deck is drawn on a grid too -- rather than
/// as a smooth airbrushed glow, which is the one look nothing else in this
/// sky has.
const BAND_BLOCK: u32 = 3;

impl StarField {
    /// The sky of `seed`. A pure function of it: the same seed gives the
    /// same texels on every machine, and that is the whole contract.
    pub fn generate(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let band = Band::new(&mut rng);
        let mut stars = Vec::new();
        let mut figures = Vec::new();

        // The pole star, which every world has because it is where the
        // pole is: a little warm, and bright but not the brightest.
        stars.push(Star { dir: POLE, light: tinted(0.85, TINTS[2]), big: true });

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
            stars.push(Star { dir, light: tinted(level, TINTS[if i == 0 { 3 } else { 0 }]), big: true });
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
            let lead_tint = TINTS[1 + (rng.next() % 4) as usize];
            let mut figure = Vec::new();
            for (i, &(x, y)) in SHAPES[shape].iter().enumerate() {
                let jitter = ((rng.unit() - 0.5) * 0.012, (rng.unit() - 0.5) * 0.012);
                let offset = ((x * c - y * s) * scale + jitter.0, (x * s + y * c) * scale + jitter.1);
                let dir = on_sphere(centre, e1, e2, offset);
                let light = if i == lead { tinted(1.0, lead_tint) } else { tinted(0.62 + rng.unit() * 0.2, TINTS[(rng.next() % 3) as usize]) };
                figure.push(stars.len());
                stars.push(Star { dir, light, big: true });
            }
            figures.push(figure);
        }

        // The field, evenly, then the faint crowd in the band.
        for _ in 0..FIELD_STARS {
            let dir = rng.direction();
            let level = rng.level();
            // Colour only shows on a bright star; a faint one is white.
            let tint = if level >= 3 && rng.unit() < 0.45 { TINTS[1 + (rng.next() % 4) as usize] } else { TINTS[0] };
            stars.push(Star { dir, light: tinted(LEVELS[level], tint), big: false });
        }
        let mut crowded = 0;
        while crowded < BAND_STARS {
            let dir = rng.direction();
            if rng.unit() < band.glow(dir) {
                let level = if rng.unit() < 0.7 { 0 } else { 1 };
                stars.push(Star { dir, light: tinted(LEVELS[level], TINTS[0]), big: false });
                crowded += 1;
            }
        }

        let texels = paint(&stars, &band);
        Self { stars, figures, band_normal: band.normal, texels }
    }
}

fn tinted(level: f32, tint: [f32; 3]) -> [f32; 3] {
    tint.map(|c| c * level)
}

/// The picture: every star into its cell, the brighter of two winning a
/// cell they share, and the band into alpha, a block at a time.
fn paint(stars: &[Star], band: &Band) -> Vec<u8> {
    let side = FACE_CELLS as usize;
    let mut texels = vec![0u8; side * side * FACES as usize * 4];
    let at = |face: u32, column: u32, row: u32| ((face as usize * side + row as usize) * side + column as usize) * 4;
    // The band first, so the stars' loop below never has to think about it.
    for face in 0..FACES {
        for block_row in (0..FACE_CELLS).step_by(BAND_BLOCK as usize) {
            for block_column in (0..FACE_CELLS).step_by(BAND_BLOCK as usize) {
                let middle = |start: u32| (start + BAND_BLOCK / 2).min(FACE_CELLS - 1);
                let glow = band.glow(cell_centre(face, middle(block_column), middle(block_row)));
                // Four steps above nothing: the band is drawn in flat
                // tones, as the clouds are, and its faint wings stop
                // where the first step does.
                let step = (glow * 4.0 + 0.15).floor().clamp(0.0, 4.0);
                let alpha = (step * 63.75).round() as u8;
                for row in block_row..(block_row + BAND_BLOCK).min(FACE_CELLS) {
                    for column in block_column..(block_column + BAND_BLOCK).min(FACE_CELLS) {
                        texels[at(face, column, row) + 3] = alpha;
                    }
                }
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

/// How far round the sky has turned, in turns: one a day with the sun,
/// plus one a year on it.
pub fn sky_turn(time_of_day: f32, world_days: f32) -> f32 {
    time_of_day + primitive_shared::season::day_of_year(world_days) / primitive_shared::season::YEAR_DAYS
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
pub fn sky_frame(time_of_day: f32, world_days: f32, latitude_degrees: f32) -> Mat3 {
    let turn = sky_turn(time_of_day, world_days) * TAU;
    Mat3::from_rotation_z(-turn) * Mat3::from_rotation_x(-latitude_degrees.clamp(-90.0, 90.0).to_radians())
}

/// Where a direction of the sky's frame is in the world: the inverse of
/// [`sky_frame`], which is its transpose.
#[cfg(test)]
pub fn to_world(frame: Mat3, sky_dir: Vec3) -> Vec3 {
    frame.transpose() * sky_dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_is_the_same_sky_and_two_seeds_are_two_skies() {
        let (a, again, b) = (StarField::generate(1337), StarField::generate(1337), StarField::generate(1338));
        assert_eq!(a.stars, again.stars, "one seed made two different lists of stars");
        assert!(a.texels == again.texels, "one seed painted two different pictures");
        assert!(a.texels != b.texels, "seeds 1337 and 1338 share a sky");
        // Not merely different somewhere: the bright stars, the ones a
        // player would recognise, are not in the same places.
        let bright = |field: &StarField| -> Vec<(u32, u32, u32)> {
            field.stars.iter().filter(|s| s.light.iter().cloned().fold(0.0, f32::max) > 0.9).map(|s| cell_of(s.dir)).collect()
        };
        let (bright_a, bright_b) = (bright(&a), bright(&b));
        let shared = bright_a.iter().filter(|c| bright_b.contains(c)).count();
        assert!(shared * 4 < bright_a.len(), "{shared} of {} bright stars are where the other seed has one", bright_a.len());
        assert!((a.band_normal.dot(b.band_normal)).abs() < 0.999, "both seeds' bands run the same way");
    }

    #[test]
    fn every_world_has_its_pole_star_on_the_pole_and_its_pointers_lined_up_on_it() {
        for seed in [0, 1, 1337, 99_999] {
            let field = StarField::generate(seed);
            assert_eq!(field.stars[0].dir, POLE, "seed {seed}: the first star is not the pole star");
            let (face, column, row) = cell_of(POLE);
            assert_eq!((column, row), (STAR_GRID, STAR_GRID), "the pole is not in the middle of its cell");
            let i = ((face * FACE_CELLS + row) * FACE_CELLS + column) as usize * 4;
            assert!(field.texels[i..i + 3].iter().any(|&b| b > 150), "seed {seed}: no star painted on the pole");
            // The bowl's far side, extended, runs to the pole.
            let pointer = &field.figures[0];
            let (near, far) = (field.stars[pointer[0]].dir, field.stars[pointer[1]].dir);
            let plane = near.cross(far).normalize();
            assert!(plane.dot(POLE).abs() < 0.01, "seed {seed}: the pointers do not point at the pole");
        }
    }

    #[test]
    fn a_figure_s_stars_are_bright_and_each_has_a_cell_of_its_own() {
        let field = StarField::generate(7);
        assert_eq!(field.figures.len(), FIGURES + 1);
        for figure in &field.figures {
            let cells: Vec<_> = figure.iter().map(|&i| cell_of(field.stars[i].dir)).collect();
            for (i, a) in cells.iter().enumerate() {
                assert!(!cells[i + 1..].contains(a), "two stars of one figure share a cell");
            }
            for &i in figure {
                let lead = field.stars[i].light.iter().cloned().fold(0.0, f32::max);
                assert!(lead > LEVELS[3], "a figure has a star of {lead}, as faint as the field");
                assert!(field.stars[i].big, "a figure's star is drawn the size of a field star");
            }
        }
    }

    #[test]
    fn the_band_is_a_band_and_not_a_veil() {
        // Bright along its own great circle, dark a quarter turn off it.
        let field = StarField::generate(42);
        let (face, column, row) = cell_of(field.band_normal);
        let i = ((face * FACE_CELLS + row) * FACE_CELLS + column) as usize * 4 + 3;
        assert_eq!(field.texels[i], 0, "the band's pole is inside the band");
        let lit = field.texels.chunks(4).filter(|t| t[3] > 0).count();
        let share = lit as f32 / (field.texels.len() / 4) as f32;
        assert!((0.08..0.45).contains(&share), "the band covers {share:.2} of the sky");
    }

    #[test]
    fn a_cell_s_middle_falls_in_that_cell() {
        for face in 0..FACES {
            // Not the outermost row and column: those are half cells whose
            // middles lie on the face's edge, where the neighbouring face
            // wins the tie -- in the shader as here.
            for (column, row) in [(1, 1), (1, 299), (STAR_GRID, STAR_GRID), (17, 233), (299, 1)] {
                assert_eq!(cell_of(cell_centre(face, column, row)), (face, column, row));
            }
        }
    }

    #[test]
    fn the_pole_star_stands_as_high_as_the_latitude_due_north_all_night() {
        for latitude in [-60.0f32, -20.0, 0.0, 15.0, 45.0, 72.0, 89.0] {
            for hour in [0.0f32, 0.13, 0.5, 0.77] {
                for day in [0.0f32, 9.5, 31.0] {
                    let frame = sky_frame(hour, day + hour, latitude);
                    let pole = to_world(frame, POLE);
                    let elevation = pole.y.clamp(-1.0, 1.0).asin().to_degrees();
                    assert!((elevation - latitude).abs() < 0.05, "at {latitude} the pole stands at {elevation}");
                    if latitude.abs() < 89.0 {
                        assert!(pole.x.abs() < 1e-4 && pole.z < 0.0, "at {latitude} the pole is not due north: {pole}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_stars_turn_the_way_the_sun_does() {
        // The axis a star on the sky's equator turns about between two
        // close hours, seen from the equator, against the sun's. The sun's
        // circle is tilted a quarter toward the south, so its axis is
        // fourteen degrees off the true one; the sense is what this holds,
        // and the old shader had it backwards.
        let star = Vec3::X;
        let at = |hour: f32| to_world(sky_frame(hour, 3.0 + hour, 0.0), star);
        let axis = at(0.25).cross(at(0.26)).normalize();
        let sun_axis = sun_dir(0.25).cross(sun_dir(0.26)).normalize();
        assert!(axis.dot(sun_axis) > 0.9, "the stars turn about {axis}, the sun about {sun_axis}");
    }

    fn sun_dir(hour: f32) -> Vec3 {
        -crate::engine::sky::Sky::new(hour, 1200.0).sun_direction()
    }

    /// **The sky has to compile for a phone, and only a phone would find
    /// out that it does not.** The seeded sky brought the shader its first
    /// `textureLoad` with no sampler beside it and its first private array
    /// indexed by a run-time number (the moon's rows), and GLES is where
    /// both of those are rewritten the most. So the sky's fragment stage is
    /// written out as GLSL ES 3.0, as wgpu's GL backend hands it to an
    /// Android driver, at every lighting step.
    #[test]
    fn the_sky_shader_compiles_for_a_phone() {
        use naga::back::glsl;
        use naga::valid::{Capabilities, ValidationFlags, Validator};
        let source = include_str!("sky.wgsl");
        for step in 0..3u32 {
            let text = source.replacen("const LIGHTING: u32 = 0u;", &format!("const LIGHTING: u32 = {step}u;"), 1);
            let module = naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| panic!("sky.wgsl failed to parse:
{}", e.emit_to_string(&text)));
            let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
                .validate(&module)
                .unwrap_or_else(|e| panic!("sky.wgsl at step {step} needs more than a phone offers: {e:?}"));
            let options = glsl::Options { version: glsl::Version::Embedded { version: 300, is_webgl: false }, ..Default::default() };
            for (stage, entry) in [(naga::ShaderStage::Vertex, "vs_sky"), (naga::ShaderStage::Fragment, "fs_sky")] {
                let pipeline = glsl::PipelineOptions { shader_stage: stage, entry_point: entry.to_string(), multiview: None };
                let mut out = String::new();
                glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default())
                    .and_then(|mut writer| writer.write().map(|_| ()))
                    .unwrap_or_else(|e| panic!("{entry} at step {step} cannot be written as GLSL ES: {e:?}"));
                assert!(out.contains("void main"), "{entry} wrote no entry point");
            }
        }
    }

    #[test]
    fn the_star_grid_is_the_shader_s_grid() {
        let source = include_str!("sky.wgsl");
        let grid: f32 = source
            .split("const STAR_GRID: f32 = ")
            .nth(1)
            .and_then(|rest| rest.split(';').next())
            .and_then(|value| value.trim().parse().ok())
            .expect("sky.wgsl declares STAR_GRID");
        assert_eq!(grid, STAR_GRID as f32, "the picture is painted on another grid than the shader reads");
    }
}
