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
//! (`MOON_ROWS` in `sky.wgsl`), because sixteen numbers in a shader cost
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
mod tests {
    use super::*;
    use crate::engine::sky::Sky;

    #[test]
    fn every_row_of_the_picture_is_sixteen_pixels() {
        for (i, line) in PICTURE.iter().enumerate() {
            assert_eq!(line.chars().count(), SIDE, "row {i} of the moon is {} wide", line.chars().count());
        }
    }

    #[test]
    fn the_shader_carries_this_picture() {
        let source = include_str!("sky.wgsl");
        let list = source
            .split("MOON_ROWS: array<u32, 16> = array<u32, 16>(")
            .nth(1)
            .and_then(|rest| rest.split(')').next())
            .expect("sky.wgsl declares MOON_ROWS");
        let shader: Vec<u32> = list
            .split(',')
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .map(|word| u32::from_str_radix(word.trim_start_matches("0x").trim_end_matches('u'), 16).expect("a hex word"))
            .collect();
        let wanted = rows();
        assert_eq!(
            shader,
            wanted.to_vec(),
            "the shader's moon is not the picture; paste these in:\n{}",
            wanted.iter().map(|r| format!("0x{r:08x}u")).collect::<Vec<_>>().join(", ")
        );
    }

    #[test]
    fn the_shader_shades_the_face_with_these_numbers() {
        let source = include_str!("sky.wgsl");
        for line in [
            format!("const MOON_TERMINATOR: f32 = {TERMINATOR:?};"),
            format!("const MOON_EDGE: f32 = {EDGE:?};"),
            format!("let albedo = {DARKEST:?} + f32(tone) * {TONE_STEP:?};"),
        ] {
            assert!(source.contains(&line), "sky.wgsl does not say `{line}`");
        }
        assert!((albedo(3) - 1.0).abs() < 1e-6, "a bright crater is not full white");
    }

    /// The sky at the hour `days` carries in its fraction.
    fn sky_on(days: f32) -> Sky {
        let mut sky = Sky::new(0.0, 1200.0);
        sky.on_time_sync(days.fract(), days);
        sky
    }

    #[test]
    fn the_lit_part_of_the_face_is_the_phase() {
        // Every eighth of a day through two months: the share of the disc
        // the shader lights is the share `moon::illumination` says is lit,
        // to within the pixel the terminator falls on.
        for step in 0..128 {
            let days = step as f32 / 8.0;
            let sky = sky_on(days);
            let share = lit_share(&face(-sky.moon_direction(), sky.moon_light()));
            let wanted = primitive_shared::moon::illumination(sky.world_days());
            assert!(
                (share - wanted).abs() < 0.08,
                "on day {days} the face is {share:.2} lit and the phase says {wanted:.2}"
            );
        }
    }

    #[test]
    fn a_full_moon_is_whole_and_a_new_moon_is_dark_and_a_half_moon_is_half() {
        // `moon::START` puts the full moon on day 1 and the new on day 5.
        let full = lit_share(&face(-sky_on(1.0).moon_direction(), sky_on(1.0).moon_light()));
        let new = lit_share(&face(-sky_on(5.0).moon_direction(), sky_on(5.0).moon_light()));
        let quarter = lit_share(&face(-sky_on(3.0).moon_direction(), sky_on(3.0).moon_light()));
        assert!(full > 0.99, "the full moon has {:.0}% of its face dark", (1.0 - full) * 100.0);
        assert!(new < 0.01, "the new moon has {:.0}% of its face lit", new * 100.0);
        assert!((quarter - 0.5).abs() < 0.08, "the last quarter is {quarter:.2} lit");
    }

    #[test]
    fn a_waxing_moon_is_lit_on_the_side_toward_the_sun() {
        // Day 6 is a day after the new moon: a waxing crescent, which
        // follows the sun down. Its lit pixels are on the sun's side.
        let sky = sky_on(6.0);
        let to_moon = -sky.moon_direction();
        let shades = face(to_moon, sky.moon_light());
        let across = to_moon.cross(Vec3::Y).normalize();
        let sun_side = (-sky.sun_direction()).dot(across);
        let mut weight = 0.0;
        for row in shades.iter() {
            for (x, shade) in row.iter().enumerate() {
                if *shade != Shade::Dark && *shade != Shade::Outside {
                    weight += x as f32 - 7.5;
                }
            }
        }
        assert!(weight * sun_side > 0.0, "the crescent is lit on the side away from the sun");
    }
}
