//! **The colour grade**: what every lit colour in the world goes through on
//! its way to the screen, and the reasons for each of its numbers.
//!
//! The function itself is WGSL (`grade` in `shader.wgsl`, `sky.wgsl` and
//! `particles.wgsl`, one block carried character for character); this module
//! is where it is argued, tested and photographed. `grade_repro` in
//! `renderer` takes the same five seats with it and without it.
//!
//! ## What was asked, and what the references say
//!
//! "Сделай нормальную цветокоррекцию и поменяй немного цвет тумана. Игра
//! для меня слишком резкая. Посмотри скриншоты Vintage Story и TFC и возьми
//! их за референс."
//!
//! Looked at: the screenshots on vintagestory.at's front page (a forest
//! clearing in mist, a ruin lit by a lamp, a meadow with lavender under a
//! low sun, a village at noon) and the gallery of TerraFirmaCraft on
//! Modrinth (a wetland with a spruce wood, a snowfield at dusk). What they
//! share, and what this game did not:
//!
//! * **Greens lean olive and sit low in saturation.** A VS meadow is
//!   yellow-green, a TFC spruce wood sage; neither has a single pixel of the
//!   pure grass green this game's turf was -- about (0.16, 0.42, 0.05) in
//!   linear light at noon, green leading red two and a half times.
//! * **Shadows are never ink.** A VS ruin lit by one lamp still shows the
//!   wall on the far side of the room as a dark brown, not as black.
//! * **The brightest things do not clip.** Sunlit sand and cloud stop a
//!   little short of paper white, so the top of the picture has shape.
//! * **Middle tones are warm, the sky is cool.** The light on a VS
//!   hillside is a shade to the gold side even at noon, against a soft
//!   blue overhead.
//! * **Distance goes pale.** A ridge two hundred blocks off is lighter and
//!   greyer than the one in front of it, into a milky horizon -- not into a
//!   blue the colour of the sky above.
//!
//! The first four are the grade; the fifth is the fog (`Fog::horizon_haze`)
//! and the air (`AIR_LIGHT` in shader.wgsl).
//!
//! ## Why a function at the end of each shader and not a pass
//!
//! A grade is classically a full-screen pass over the finished frame, and
//! this game has no such pass to put it in: at full resolution the main
//! pass draws straight into the swapchain image, and the only full-screen
//! work is the sky's upscale (`sky_blit.wgsl`), which covers the sky alone.
//! Three ways were weighed:
//!
//! * **A new full-screen pass** -- one place, everything graded including
//!   whatever is drawn later. On a tile-based GPU it is the expensive one:
//!   the main pass would have to *store* its colour to memory instead of
//!   resolving into the swapchain, and the grade would read it all back --
//!   about 13 MB a frame of traffic at the phone's 1.6 megapixels, before
//!   a single instruction of grading. It would also grade the interface,
//!   which must not be.
//! * **Folding it into the scene blit**, which exists when the resolution
//!   is scaled -- free there, and absent at 100%, which is most machines.
//!   A look that depends on the resolution setting is not a look.
//! * **A function at the end of the fragment shaders that write the world**
//!   -- chosen. No pass, no bandwidth, the interface untouched by
//!   construction. What it costs is arithmetic per shaded fragment: a dot,
//!   two mixes, one division per channel and a handful of multiplies --
//!   about twenty-five instructions, against the several hundred the
//!   terrain fragment already runs, and no fetch. The four ablations in
//!   `engine::opt` put the *whole* light at 0.54 ms and the fog, which is a
//!   comparable handful of arithmetic, at 1.06 ms with its `glow_over` in
//!   it; this is smaller than either. Measure it with
//!   `PRIMITIVE_OPT_GRADE=0`, which compiles it out.
//!
//! The cost of the choice is that **the function lives in three files**.
//! `every_shader_that_writes_the_world_grades_it_the_same_way` holds them
//! together, for the reason the shared horizon is held: the terrain fades
//! into the fog colour and the sky is that colour at its horizon, and two
//! grades would draw the meeting as a line round the world.
//!
//! **Blending is graded per layer**, which is not the same as grading the
//! result: water and particles are graded and then laid over a graded
//! scene. The grade is close enough to linear across the range a blend
//! spans that nothing can be seen of it, and the cracks, which *multiply*
//! the block under them, are not graded at all -- a multiplier has no
//! colour of its own to grade.
//!
//! ## Rejected
//!
//! * **A filmic curve (ACES, Reinhard) over the whole range.** The note
//!   over `KNEE` in shader.wgsl says why: this game's exposure is numbers
//!   people argued over, the night and the ambient floor, and a curve that
//!   darkens the middle to make room at the top moves all of them. The
//!   curve here brightens the middle a little and keeps black at black.
//! * **A lookup table.** One texture fetch more on every fragment of a
//!   phone whose fetches the ablations already priced at 2.18 ms, for a
//!   transform that five numbers describe.
//! * **Repainting the grass texture and the tints.** The green is not only
//!   in the turf -- it is in the leaves, the tall grass, the moss and every
//!   biome's `climate_tint` -- and the warmth and the soft top are not in
//!   any texture at all.

use glam::Vec3;
use std::sync::OnceLock;

const BLOCK_FROM: &str = "// ---- the grade, shared with sky.wgsl and particles.wgsl ----";
const BLOCK_TO: &str = "// ---- end of the shared grade ----";

/// The shared block of `source`, line endings made one.
fn block(name: &str, source: &str) -> String {
    let start = source.find(BLOCK_FROM).unwrap_or_else(|| panic!("{name} has no shared grade"));
    let end = source[start..].find(BLOCK_TO).unwrap_or_else(|| panic!("{name}'s shared grade never ends")) + start;
    source[start..end].replace("\r\n", "\n")
}

/// A constant of the shared block, read off the shader.
fn wgsl(source: &str, name: &str) -> Vec<f32> {
    let line = source
        .lines()
        .find(|l| l.starts_with(&format!("const {name}:")))
        .unwrap_or_else(|| panic!("the grade has no {name}"));
    let value = line.split('=').nth(1).expect("a value").trim().trim_end_matches(';');
    let inner = value.strip_prefix("vec3<f32>(").map_or(value, |v| v.trim_end_matches(')'));
    inner.split(',').map(|n| n.trim().parse::<f32>().expect("a number")).collect()
}

/// The grade's numbers, as the shader has them.
struct Numbers {
    luma: Vec3,
    saturation: f32,
    foliage_saturation: f32,
    olive: f32,
    curve: f32,
    gain: f32,
    lift: Vec3,
    warm: Vec3,
}

/// **Read off `shader.wgsl` once, not written down twice.** The CPU needs
/// the grade for one colour a frame -- the clear behind everything, which
/// has to be what the sky and the fog are once graded -- and a second copy
/// of eight numbers is a second place for one of them to be changed and
/// not the other. Parsing the shipped text at the first call costs a
/// microsecond once.
fn numbers() -> &'static Numbers {
    static NUMBERS: OnceLock<Numbers> = OnceLock::new();
    NUMBERS.get_or_init(|| {
        let source = block("shader.wgsl", include_str!("shader.wgsl"));
        let one = |name: &str| wgsl(&source, name)[0];
        let three = |name: &str| Vec3::from_slice(&wgsl(&source, name));
        Numbers {
            luma: three("GRADE_LUMA"),
            saturation: one("GRADE_SATURATION"),
            foliage_saturation: one("GRADE_FOLIAGE_SATURATION"),
            olive: one("GRADE_OLIVE"),
            curve: one("GRADE_CURVE"),
            gain: one("GRADE_GAIN"),
            lift: three("GRADE_LIFT"),
            warm: three("GRADE_WARM"),
        }
    })
}

/// `grade` in shader.wgsl, line for line, on the shader's own numbers --
/// or the colour untouched when `engine::opt::grade` is off, as the shader
/// would be compiled.
pub fn grade(c: Vec3) -> Vec3 {
    if !crate::engine::opt::grade() {
        return c;
    }
    let n = numbers();
    let c = c.max(Vec3::ZERO);
    let luma = c.dot(n.luma);
    let lead = c.y - c.x.max(c.z);
    let foliage = (lead / (c.y + 1e-4) * 2.5).clamp(0.0, 1.0);
    let keep = n.saturation + (n.foliage_saturation - n.saturation) * foliage;
    let mut g = Vec3::splat(luma).lerp(c, keep);
    g.x += foliage * n.olive * (g.y - g.x).max(0.0);
    g = g * ((1.0 + n.curve) * n.gain) / (g + Vec3::splat(n.curve));
    let l = g.dot(n.luma).clamp(0.0, 1.0);
    let middle = 6.75 * l * (1.0 - l) * (1.0 - l);
    g *= Vec3::ONE + n.warm * middle;
    n.lift + g * (Vec3::ONE - n.lift)
}

#[cfg(test)]
mod tests {
    use super::{block, grade};
    use glam::Vec3;

    /// The sky, the terrain and the particles grade alike, or the horizon
    /// shows. See the module note.
    #[test]
    fn every_shader_that_writes_the_world_grades_it_the_same_way() {
        let terrain = block("shader.wgsl", include_str!("shader.wgsl"));
        assert!(terrain.contains("fn grade("), "the shared block lost its function");
        assert_eq!(terrain, block("sky.wgsl", include_str!("sky.wgsl")), "the sky grades differently from the terrain");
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
        let sky = include_str!("sky.wgsl").replace("\r\n", "\n");
        assert!(body(&sky, "fn fs_sky(").trim_end().ends_with("return vec4<f32>(grade(colour), 1.0);"));
        let particles = include_str!("particles.wgsl").replace("\r\n", "\n");
        assert!(body(&particles, "fn fs_main(").contains("grade(colour.rgb)"));
        // The hotbar and the overlay are the interface: never graded.
        for (name, source) in [("hotbar.wgsl", include_str!("hotbar.wgsl")), ("overlay.wgsl", include_str!("overlay.wgsl"))] {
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
}
