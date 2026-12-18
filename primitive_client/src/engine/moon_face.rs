//! The moon's face: sixteen pixels across, with its seas on it, lit from
//! where the sun is.
//!
//! "Сделай нормальную луну с фазами." The phases were already right -- the
//! month (`primitive_shared::moon`), the moon's place in the sky by it, the
//! night's light by it -- and the moon itself was a smooth grey disc with a
//! smoothstep for a terminator: the one round, airbrushed thing in a sky
//! whose stars are squares and whose clouds are drawn on a grid. Now it is a
//! pixel-art picture the size of a block's: sixteen pixels across, four
//! tones, the dark seas a person knows the real moon by, and a terminator
//! that falls on pixel edges.
//!
//! ## Where each part lives
//!
//! The picture is [`PICTURE`], here, where it can be read and redrawn --
//! a module compiled for the tests only, because nothing at run time reads
//! it. The
//! shader carries it packed, two bits a pixel and one `u32` a row
//! (`engine::sky::MOON_ROWS`, written over the engine's plain disc in
//! `sky.wgsl` by `engine::sky::wgsl`), because sixteen numbers in a shader cost
//! nothing and a texture binding for a sixteen-pixel picture costs a slot
//! the phone path counts. `the_shader_carries_this_picture` holds the two
//! copies together.
//!
//! [`face`] is the shader's per-pixel arithmetic again, in Rust, so that the
//! property the owner asked for -- that the lit part *is* the phase -- is a
//! test rather than a picture somebody has to judge.

use glam::Vec3;

/// Pixels across the moon's face.
pub const SIDE: usize = 16;

/// The near side, north up, as seen from the north: the great dark seas in
/// the upper left (Imbrium running into Procellarum down the left limb),
/// Serenitatis and Tranquillitatis right of the middle, Crisium alone at the
/// right edge, Nubium and Humorum low on the left, the bright highlands
/// filling the south, Copernicus a bright point left of the middle and
/// Tycho a bright point low down.
///
/// `#` a dark sea, `:` a pale one, `.` highland, `o` a bright young crater.
/// A space is outside the disc; which pixels are inside is decided by the
/// geometry, so a space is only there to make the picture readable.
pub const PICTURE: [&str; SIDE] = [
    "     ......     ",
    "   ..:::::...   ",
    "  .:####..#:..  ",
    " ::#####.###... ",
    " :#######.##:#. ",
    ".:#####:..###.#.",
    ".####:..:####...",
    ".###:.o..:###:..",
    ".####:...:.:##:.",
    "..###:.....:##..",
    "..:##..:#:..#:..",
    " .:##..:##:.... ",
    " ..::.......... ",
    "  .....o......  ",
    "   ..........   ",
    "     ......     ",
];

/// The tone of a picture character, 0 darkest to 3 brightest.
fn tone(c: char) -> u32 {
    match c {
        '#' => 0,
        ':' => 1,
        'o' => 3,
        _ => 2,
    }
}

/// How much light a tone sends back, as the shader turns it into one:
/// `DARKEST + tone * TONE_STEP`. The darkest sea is under half the
/// highland's brightness, which is about the real moon's ratio. The first
/// numbers (0.52 and 0.16) were the same ratio on paper and a blank face on
/// the screen: the grade eases the top of the range, and the seas came out
/// a shade of grey a player had to be told were there.
pub fn albedo(tone: u32) -> f32 {
    DARKEST + tone as f32 * TONE_STEP
}

/// The darkest sea's albedo, and what each tone above it adds.
pub const DARKEST: f32 = 0.43;
pub const TONE_STEP: f32 = 0.19;

/// The picture packed as the shader holds it: a row a word, two bits a
/// pixel, the leftmost pixel in the lowest bits.
pub fn rows() -> [u32; SIDE] {
    let mut rows = [0u32; SIDE];
    for (row, line) in rows.iter_mut().zip(PICTURE) {
        for (x, c) in line.chars().enumerate() {
            *row |= tone(c) << (x * 2);
        }
    }
    rows
}

/// How far into the lit side, as the cosine to the sun, a pixel has to be to
/// take the full light. Short of it and still facing the sun is the
/// terminator's own tone, [`EDGE`]: one step between lit and dark, the way a
/// pixel artist shades a ball, and about a pixel wide at the half moon.
pub const TERMINATOR: f32 = 0.18;

/// The terminator's tone, as a share of the full light.
pub const EDGE: f32 = 0.62;

/// What one pixel of the face is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shade {
    /// Not on the disc.
    Outside,
    /// On the night side: earthshine only.
    Dark,
    /// On the terminator.
    Edge,
    /// In full sunlight.
    Lit,
}

/// The face as the shader draws it: the moon toward `to_moon` lit from
/// `light` (`Sky::moon_light`), pixel by pixel, rows from the top.
///
/// The same arithmetic as the moon in `fs_sky`: the disc's right is
/// `to_moon x up`, its up is `right x to_moon`, a pixel is on the disc when
/// its middle is, and its normal is the sphere's under that middle.
pub fn face(to_moon: Vec3, light: Vec3) -> [[Shade; SIDE]; SIDE] {
    let across = to_moon.cross(Vec3::Y).normalize();
    let upward = across.cross(to_moon);
    let mut out = [[Shade::Outside; SIDE]; SIDE];
    let half = SIDE as f32 / 2.0;
    for (py, row) in out.iter_mut().enumerate() {
        for (px, pixel) in row.iter_mut().enumerate() {
            let u = (px as f32 + 0.5) / half - 1.0;
            let v = 1.0 - (py as f32 + 0.5) / half;
            let r2 = u * u + v * v;
            if r2 > 1.0 {
                continue;
            }
            let normal = across * u + upward * v - to_moon * (1.0 - r2).sqrt();
            let sunward = normal.dot(light);
            *pixel = if sunward > TERMINATOR {
                Shade::Lit
            } else if sunward > 0.0 {
                Shade::Edge
            } else {
                Shade::Dark
            };
        }
    }
    out
}

/// The share of the disc's pixels in sunlight, terminator included.
pub fn lit_share(face: &[[Shade; SIDE]; SIDE]) -> f32 {
    let (mut lit, mut disc) = (0, 0);
    for shade in face.iter().flatten() {
        match shade {
            Shade::Outside => {}
            Shade::Dark => disc += 1,
            Shade::Edge | Shade::Lit => {
                disc += 1;
                lit += 1;
            }
        }
    }
    lit as f32 / disc.max(1) as f32
}

#[cfg(test)]
#[path = "moon_face_tests.rs"]
mod tests;
