//! **The colour grade, on the CPU**: the WGSL function every shader that
//! writes the world ends in, worked line for line on numbers a game hands
//! over -- for the one colour a frame needs graded before any shader runs,
//! the clear behind everything, which has to be what the sky and the fog
//! come out as once graded.
//!
//! The look is the game's: the eight numbers (how far greens turn olive,
//! how much saturation stays, the warmth of the middle tones, the lift
//! under the shadows) and the argument for each are in the game's
//! `engine/grade.rs`, beside the screenshots they were taken against. What
//! is here is the arithmetic and the way the numbers are read.
//!
//! ## Read off the shader, not written down twice
//!
//! A game's shaders carry the function and its constants in a block
//! between two marker lines ([`GRADE_FROM`], [`GRADE_TO`]), the same text
//! in every shader that grades. [`Grade::read`] takes the numbers out of
//! that block, so the CPU's copy of the grade cannot be changed in one
//! place and not the other. Weighed against:
//!
//! * **A struct of numbers the game fills by hand** -- one more copy of
//!   eight numbers, and the one that would be forgotten when the shader's
//!   are retuned: the clear colour would then disagree with the horizon by
//!   a band the width of the sky.
//! * **The numbers as `const`s here, substituted into the shader** -- the
//!   right shape once the shaders are the engine's (a specialisation like
//!   the atlas's fetch), and the wrong one while the shaders are still a
//!   game's text that its own tests read as written.

use glam::Vec3;

/// The line a shader's shared grade block starts at.
///
/// The marker names the game's three grading shaders because it is their
/// text; a shader that grades carries this line exactly.
pub const GRADE_FROM: &str = "// ---- the grade, shared with sky.wgsl and particles.wgsl ----";
/// The line the shared grade block ends at.
pub const GRADE_TO: &str = "// ---- end of the shared grade ----";

/// The shared grade block of `source`, line endings made one. `name` is
/// the shader's, for the panic.
pub fn shared_block(name: &str, source: &str) -> String {
    let start = source.find(GRADE_FROM).unwrap_or_else(|| panic!("{name} has no shared grade"));
    let end = source[start..].find(GRADE_TO).unwrap_or_else(|| panic!("{name}'s shared grade never ends")) + start;
    source[start..end].replace("\r\n", "\n")
}

/// A constant of a shared block, read off the shader: one number for an
/// `f32`, three for a `vec3<f32>`.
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    /// What brightness is, per channel (`GRADE_LUMA`).
    pub luma: Vec3,
    /// How much of a colour's saturation stays (`GRADE_SATURATION`).
    pub saturation: f32,
    /// The same, for a colour green leads (`GRADE_FOLIAGE_SATURATION`).
    pub foliage_saturation: f32,
    /// How far such a green is turned toward olive (`GRADE_OLIVE`).
    pub olive: f32,
    /// The tone curve's shoulder (`GRADE_CURVE`).
    pub curve: f32,
    /// The tone curve's height (`GRADE_GAIN`).
    pub gain: f32,
    /// What black is lifted to (`GRADE_LIFT`).
    pub lift: Vec3,
    /// How much warmer the middle tones are made (`GRADE_WARM`).
    pub warm: Vec3,
}

impl Grade {
    /// The numbers of the shared block in `source`. Panics, naming `name`
    /// and the constant, if the block or any of its eight constants is
    /// missing: a grade read half-way would be a clear colour that is
    /// quietly wrong.
    pub fn read(name: &str, source: &str) -> Grade {
        let block = shared_block(name, source);
        let one = |constant: &str| wgsl(&block, constant)[0];
        let three = |constant: &str| Vec3::from_slice(&wgsl(&block, constant));
        Grade {
            luma: three("GRADE_LUMA"),
            saturation: one("GRADE_SATURATION"),
            foliage_saturation: one("GRADE_FOLIAGE_SATURATION"),
            olive: one("GRADE_OLIVE"),
            curve: one("GRADE_CURVE"),
            gain: one("GRADE_GAIN"),
            lift: three("GRADE_LIFT"),
            warm: three("GRADE_WARM"),
        }
    }

    /// `grade` in the shader, line for line.
    pub fn apply(&self, c: Vec3) -> Vec3 {
        let n = self;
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
}

#[cfg(test)]
#[path = "grade_tests.rs"]
mod tests;
