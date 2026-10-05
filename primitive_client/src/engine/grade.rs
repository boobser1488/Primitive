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
#[path = "grade_tests.rs"]
mod tests;
