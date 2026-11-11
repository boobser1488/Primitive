use super::{block, grade};
use glam::Vec3;

/// The sky, the terrain and the particles grade alike, or the horizon
/// shows. See the module note.
#[test]
fn every_shader_that_writes_the_world_grades_it_the_same_way() {
    let terrain = block("shader.wgsl", include_str!("shader.wgsl"));
    assert!(terrain.contains("fn grade("), "the shared block lost its function");
    assert_eq!(terrain, block("sky.wgsl", crate::engine::sky::wgsl()), "the sky grades differently from the terrain");
    assert_eq!(
        terrain,
        block("particles.wgsl", include_str!("particles.wgsl")),
        "the particles grade differently from the terrain"
    );
}

/// **The grade is where colour leaves each shader**, not somewhere on
/// the way. A grade applied before the fog would grade the near field
/// and not the horizon, and the far hills would stop meeting the sky.
#[test]
fn the_world_s_colour_is_graded_as_it_leaves_each_shader_and_nowhere_else() {
    let terrain = include_str!("shader.wgsl").replace("\r\n", "\n");
    let body = |source: &str, name: &str| -> String {
        let start = source.find(name).unwrap_or_else(|| panic!("no {name}"));
        let end = source[start..].find("\n}\n").expect("function never ends") + start;
        source[start..end].to_string()
    };
    let lit = body(&terrain, "fn shade_lit_sky(");
    assert!(
        lit.trim_end().ends_with("return vec4<f32>(grade(color), alpha);"),
        "the terrain's light no longer ends in the grade"
    );
    assert_eq!(lit.matches("grade(").count(), 1, "the terrain grades twice");
    assert!(body(&terrain, "fn outline_colour(").contains("grade(lit)"), "the outline is not graded");
    let sky = crate::engine::sky::wgsl().replace("\r\n", "\n");
    assert!(body(&sky, "fn fs_sky(").trim_end().ends_with("return vec4<f32>(grade(sky_in(dir)), 1.0);"));
    // The sky's colour itself is ungraded, and so is the water's picture of
    // it (`fs_sky_dome`): the terrain grades the lid that mirrors it, and a
    // picture graded twice is a reflection darker and greyer than its sky.
    assert!(!body(&sky, "fn sky_in(").contains("grade("), "the sky is graded before it leaves");
    assert!(!body(&sky, "fn fs_sky_dome(").contains("grade("), "the water's sky is graded before the water grades it");
    let particles = include_str!("particles.wgsl").replace("\r\n", "\n");
    assert!(body(&particles, "fn fs_main(").contains("grade(colour.rgb)"));
    // The hotbar and the overlay are the interface: never graded.
    for (name, source) in [("hotbar.wgsl", include_str!("hotbar.wgsl")), ("overlay.wgsl", bad_engine_render::vertex::OVERLAY_WGSL)] {
        assert!(!source.contains("grade("), "{name} grades the interface");
    }
}

/// Linear light to the 0..255 the screen shows, through the sRGB curve
/// the swapchain applies.
fn screen(linear: f32) -> f32 {
    let c = linear.clamp(0.0, 1.0);
    255.0 * if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn hue_degrees(c: Vec3) -> f32 {
    let (r, g, b) = (c.x, c.y, c.z);
    let hi = r.max(g).max(b);
    let lo = r.min(g).min(b);
    let d = (hi - lo).max(1e-6);
    let h = if hi == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if hi == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h * 60.0
}

fn saturation(c: Vec3) -> f32 {
    let hi = c.max_element();
    if hi <= 0.0 { 0.0 } else { (hi - c.min_element()) / hi }
}

/// **A cave is still a cave.** The lift is there so the darkest pixel of
/// a shaded face is not ink -- and it must stop there: black comes out
/// under ten levels of 255, and the night's moonlit floor (a few
/// hundredths in linear light) is not pushed up into a dusk.
#[test]
fn black_stays_nearly_black_and_the_night_is_not_lifted_into_a_dusk() {
    let black = grade(Vec3::ZERO);
    for channel in black.to_array() {
        assert!(screen(channel) < 10.0, "black grades to {} of 255", screen(channel));
        assert!(screen(channel) > 2.0, "the shadows are not lifted at all");
    }
    let night = Vec3::splat(0.02);
    let graded = grade(night);
    assert!(
        screen(graded.y) - screen(night.y) < 12.0,
        "a moonlit floor at {} of 255 grades to {}",
        screen(night.y),
        screen(graded.y)
    );
}

/// **The top of the picture has shape.** White comes out a little under
/// paper -- the clipping of sand and cloud was part of "резкая" -- but
/// not grey: the brightest thing in the frame still reads as bright.
#[test]
fn white_is_eased_short_of_paper_and_not_into_grey() {
    let white = grade(Vec3::ONE);
    for channel in white.to_array() {
        let level = screen(channel);
        assert!((235.0..253.0).contains(&level), "white grades to {level} of 255");
    }
    // The shoulder in shader.wgsl lets a lit colour run to 1.05 (`KNEE`
    // plus `SHOULDER_ROOM`); that must not come out as paper either.
    assert!(grade(Vec3::splat(1.05)).max_element() < 1.0);
}

/// **A brighter colour stays brighter.** A tone curve that folds over
/// anywhere draws a smooth gradient -- a sky, a lamp's falloff on a wall
/// -- as a band.
#[test]
fn the_tone_curve_never_folds_over() {
    let luma = Vec3::new(0.2126, 0.7152, 0.0722);
    let mut last = -1.0;
    for step in 0..=240 {
        let v = step as f32 / 200.0;
        let out = grade(Vec3::splat(v)).dot(luma);
        assert!(out > last, "grey {v} grades darker than the grey before it");
        last = out;
    }
}

/// **The grass turns to grass.** The turf's noon colour was a hue no
/// meadow has; graded, it leans to yellow and loses a share of its
/// saturation -- and stays plainly green, because the owner asked for
/// a softer picture, not a dead one.
#[test]
fn the_turf_s_pure_green_turns_olive_and_softer_and_stays_green() {
    let turf = Vec3::new(0.16, 0.42, 0.05);
    let graded = grade(turf);
    let (before, after) = (hue_degrees(turf), hue_degrees(graded));
    assert!(after < before - 4.0, "the green's hue moved from {before:.0} to {after:.0} degrees");
    assert!((75.0..115.0).contains(&after), "the turf is no longer green: {after:.0} degrees");
    assert!(
        saturation(graded) < saturation(turf) * 0.9,
        "the turf kept {:.2} of {:.2} saturation",
        saturation(graded),
        saturation(turf)
    );
    assert!(saturation(graded) > 0.3, "the turf went grey: {:.2}", saturation(graded));
}

/// **Only the greens pay the greens' price.** Stone, skin and the sky are
/// not foliage: the extra desaturation and the turn to olive must not
/// reach them, or a blue sky goes teal and a face goes grey.
#[test]
fn what_is_not_green_keeps_its_hue() {
    for (name, colour) in [
        ("noon sky", Vec3::new(0.35, 0.58, 0.94)),
        ("sand", Vec3::new(0.62, 0.52, 0.33)),
        ("skin", Vec3::new(0.55, 0.36, 0.25)),
        ("clay", Vec3::new(0.45, 0.22, 0.12)),
    ] {
        let graded = grade(colour);
        let drift = (hue_degrees(graded) - hue_degrees(colour)).abs();
        assert!(drift < 6.0, "{name} moved {drift:.1} degrees of hue");
        assert!(
            saturation(graded) > saturation(colour) * 0.7,
            "{name} lost too much colour: {:.2} of {:.2}",
            saturation(graded),
            saturation(colour)
        );
    }
}

/// **Warm in the middle, neutral at the ends.** A grey of middle
/// brightness comes out a shade to the gold side; black and white do
/// not, or the night sky goes brown and the clouds cream.
#[test]
fn the_middle_tones_are_warmed_and_the_ends_are_not() {
    let mid = grade(Vec3::splat(0.25));
    assert!(mid.x > mid.z * 1.04, "a middle grey is not warmed: {mid:?}");
    let top = grade(Vec3::ONE);
    assert!(top.x / top.z < 1.02, "white is tinted: {top:?}");
}

/// **The horizon is paler and greyer than the sky, by a touch, and the
/// night's is still dark.** See `Fog::horizon_haze`.
#[test]
fn the_horizon_is_a_paler_greyer_sky_and_the_night_s_is_still_dark() {
    let haze = crate::engine::fog::Fog::horizon_haze;
    let luma = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let day = crate::engine::sky::DAY_SKY;
    let noon = haze(day);
    assert!(luma(noon) > luma(day), "the noon haze is not paler than the sky");
    assert!(noon.max_element() <= 1.0, "the noon haze is brighter than white");
    assert!(saturation(noon) < saturation(day) * 0.85, "the haze kept the sky's saturation");
    // Still the sky's hue family, not the ground's: blue leads.
    assert!(noon.z > noon.x, "the haze turned from blue to the ground's colour: {noon:?}");
    let night = Vec3::new(0.02, 0.03, 0.08) * 0.3;
    assert!(luma(haze(night)) < luma(night) * 1.1, "the night's horizon was lightened");
}
