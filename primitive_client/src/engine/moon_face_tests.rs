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
    let source = crate::engine::sky::wgsl();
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
        "the shader's moon is not the picture; paste these into `engine::sky::MOON_ROWS`:\n{}",
        wanted.iter().map(|r| format!("0x{r:08x}")).collect::<Vec<_>>().join(", ")
    );
}

#[test]
fn the_shader_shades_the_face_with_these_numbers() {
    let source = crate::engine::sky::wgsl();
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
