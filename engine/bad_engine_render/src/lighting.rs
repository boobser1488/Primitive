//! How much the light is allowed to do: the lighting quality setting.
//!
//! **Not the light map.** What a block is lit by -- the baked sky and
//! block levels -- is the flood fill's (`bad_engine_voxel::lighting`), and it is the same at
//! every step of this setting. This module decides what *colour* that
//! light is and how the frame is graded, which is a question only the
//! client has and only the renderer answers.
//!
//! ## The three steps
//!
//! * **Simple** is the game as it looked before the setting existed:
//!   the same shader text, the same pipelines, the same sky. A player who
//!   picks it pays for nothing and sees nothing new.
//! * **Balanced** is colour, which costs next to nothing because nearly
//!   all of it is decided once a frame on the CPU. The sun is golden low
//!   down and only faintly warm at noon; the part of the light that does
//!   not come straight from the sun comes from the sky and is cool, so a
//!   face turned away from the sun is bluer rather than merely darker; the
//!   sky and the distance glow toward the sun while it is low and stay the
//!   flat colour the player asked for (`sky.wgsl`, "one colour, not a
//!   gradient") the rest of the day; open ground at night sits under a
//!   moonlit blue floor while a cave keeps its own; fire is a deeper
//!   orange; and a soft shoulder keeps a sunlit face from clipping its hue
//!   away. Weather takes all of it back toward grey.
//! * **Vivid** is Balanced with the light of the hour drawn harder -- the
//!   step the HIGH preset row sets, asked for by the owner as "the look of
//!   Miniature" (a Minecraft shader, MIT; its ideas, not its code -- see
//!   `NOTICE`). The sunlit part of a face is warmed by a sun that reddens
//!   further as it sinks, the shade is the sky's blue and not only darker,
//!   the moon's beam is dim and bluish, a pale picture (snow, sand, chalk)
//!   is lifted less by the sun so it does not blow out, a face's share of
//!   the sun is cut about two and a half times sharper while a tuft rooted
//!   in the ground is lit flat (a crown is a cube and is not), a torch's light goes from near-white at the flame through yellow
//!   to orange-red at its edge, and the fog stands closer at dawn and dusk.
//!   All of it constants in the shader or colours worked out once a frame:
//!   no binding, no texture unit, nothing a phone that picks it pays a
//!   slot for.
//! * **High** is Balanced with the touches that are paid for per pixel
//!   in every frame: a wide halo of scattered light around the sun that
//!   also hazes the distance in that direction, and, when REALISTIC
//!   SHADOWS is on, a softer shadow edge from twice the filter taps.
//!   ULTRA's step, and it keeps the light it had: Vivid is not under it
//!   and not over it, it is HIGH's look beside it (see `ALL`).
//!
//! What each step costs is measured in `renderer::lighting_tools`
//! (`what_the_lighting_costs`), and what each looks like is photographed
//! there (`what_the_lighting_looks_like`).
//!
//! **Bad Engine's since step 8b-2d-i**, moved whole from a game's
//! `engine/lighting.rs`: the setting row with its serde, the two switch
//! lines and the rewrite. The shaders that carry the lines and the tests
//! that hold them to it are the game's (its terrain shader) and the
//! engine's (`sky.wgsl`); the measurements above were taken in that game.
//!
//! ## How a step reaches the GPU
//!
//! **A constant in the shader source, set before it is compiled.** Both
//! `shader.wgsl` and `sky.wgsl` declare `const LIGHTING: u32 = 0u;`, and
//! every addition past Simple sits behind `if (LIGHTING >= 1u)` or
//! `if (LIGHTING >= 2u)`. [`Quality::specialise`] rewrites that one line,
//! the renderer compiles the result, and a branch on a compile-time
//! constant is folded away by every shader compiler this game meets --
//! naga's own constant evaluator first, then FXC, DXC, the SPIR-V driver
//! or the phone's GLSL compiler. Simple does not even rewrite the line: it
//! compiles the text as it is, which is the shader the game already had
//! with some dead code in it.
//!
//! Three ways to do it were weighed:
//!
//! * **A uniform, branched on per pixel.** The cheapest to write and the
//!   one the shadow setting already turned down for the reason that
//!   applies here too: "costs nothing on Simple" would then be a
//!   measurement to repeat on every GPU, and on the phone this game is
//!   aimed at, arithmetic per pixel is precisely what was measured to be
//!   dear (`shader.wgsl`, `mottled_shade`: one extra hash was three
//!   milliseconds).
//! * **More entry points**, the way the shadows did it
//!   (`fs_solid_shadowed`). Right for one on/off switch with one reader;
//!   here it is three steps times solid, cutout, water, items and the two
//!   shadowed receivers, twelve names for what is one idea -- and each of
//!   them still has to pass the step down into the shared `shade_lit`,
//!   where it is a function argument that only *probably* gets folded.
//! * **Pipeline-overridable constants** (`override` in WGSL), which are
//!   exactly this, done by the API. wgpu 0.19 does not expose them, and
//!   the version is not free to move: it is chained to winit and
//!   android-activity (see CLAUDE.md on GameActivity).
//!
//! The price of the chosen way is that changing the setting rebuilds the
//! terrain and sky pipelines -- two shader compiles, once, on the frame
//! the row is pressed -- which is the same bargain `set_shadows` makes.

use std::borrow::Cow;

/// How much the lighting does. See the module note for each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Simple,
    Balanced,
    Vivid,
    High,
}

/// The line both shaders carry, exactly as written there.
///
/// Matched whole rather than by pattern, so that a shader edit which
/// reformats it fails `every_shader_carries_the_lighting_switch_exactly_once`
/// instead of silently compiling every step as Simple.
pub const SWITCH: &str = "const LIGHTING: u32 = 0u;";

/// The second line `shader.wgsl` carries: whether the Vivid step's
/// touches are compiled in. Matched whole for the same reason as
/// [`SWITCH`]. Only the terrain shader has it -- the sky draws Vivid as
/// Balanced, and the fog that comes closer at dawn is worked out on the
/// CPU (`fog::Fog::for_frame`) -- so a source without it is handed back
/// with only the level rewritten.
pub const VIVID_SWITCH: &str = "const VIVID: bool = false;";

/// **How Vivid was made a step of its own, and what was turned down.**
///
/// * **A level of `LIGHTING` past High** (3, branches on `>= 3u`) -- the
///   one-line way, and wrong: every `>= 2u` branch would come with it,
///   and those are ULTRA's halo and soft ring. HIGH would have paid for
///   the halo it never had, and the step could not be "Balanced and
///   this" without unpicking every comparison in two shaders.
/// * **Changing what Balanced draws** -- HIGH's row already says
///   Balanced, so this was the zero-row change. But a player who set the
///   light to СРЕДНЕЕ by hand, on any preset, would have had the picture
///   changed under them, and the owner's word was HIGH only.
/// * **A uniform flag** -- the reasons the module note gives against a
///   uniform for the whole setting, and a phone pays for the branch.
///
/// So Vivid is level 1, Balanced's, and a second constant on top of it.
pub const VIVID_ON: &str = "const VIVID: bool = true;";

impl Quality {
    /// Every step, worst to best -- the order the settings row walks, so
    /// that pressing *right* makes the picture better, as on every other
    /// row. Vivid stands where its preset stands, between MEDIUM's light
    /// and ULTRA's: pressing right from Balanced lands on HIGH's look and
    /// once more on ULTRA's.
    pub const ALL: [Quality; 4] = [Quality::Simple, Quality::Balanced, Quality::Vivid, Quality::High];

    /// The number the shader's `LIGHTING` constant is set to. Vivid's is
    /// Balanced's: see [`VIVID_ON`] for why it is not a level of its own.
    pub fn level(self) -> u32 {
        match self {
            Quality::Simple => 0,
            Quality::Balanced | Quality::Vivid => 1,
            Quality::High => 2,
        }
    }

    /// Whether the shader's `VIVID` touches are compiled in.
    pub fn is_vivid(self) -> bool {
        self == Quality::Vivid
    }

    /// Whether anything past the old look is switched on.
    pub fn is_simple(self) -> bool {
        self == Quality::Simple
    }

    /// `source` with its `LIGHTING` constant set to this step.
    ///
    /// **Simple hands the text back untouched**, borrowed: the pipelines
    /// it builds are compiled from the very string they were compiled
    /// from before this setting existed.
    pub fn specialise(self, source: &str) -> Cow<'_, str> {
        if self.is_simple() {
            return Cow::Borrowed(source);
        }
        let levelled = source.replacen(SWITCH, &format!("const LIGHTING: u32 = {}u;", self.level()), 1);
        if self.is_vivid() {
            return Cow::Owned(levelled.replacen(VIVID_SWITCH, VIVID_ON, 1));
        }
        Cow::Owned(levelled)
    }
}

/// Simple, everywhere.
///
/// **The rule was Balanced by default if it measured within the noise of
/// Simple, and it does not.** `what_the_lighting_costs`, the savanna at
/// 1920x1080 with four samples on a GTX 1050 Ti: looking into the sunset
/// Balanced is 0.16-0.17 ms over Simple, about five per cent; with the sun
/// behind the camera and a crown of acacia filling the lower half of the
/// frame it is 0.59-0.68 ms, fifteen per cent, and that is not noise.
/// Simple itself is the shader from before the setting to within noise
/// (3.159 against 3.133 ms, 3.950 against 4.029). So a player who never
/// opens the settings pays nothing, and the row is where the warmer light
/// is chosen -- the way the shadows are.
///
/// **Where the cost is, measured rather than guessed**
/// (`LIGHTING_ABLATE`). Taking the whole terrain side of Balanced out
/// brings the frame back to Simple, so it is per-fragment work, not the
/// sky and not the CPU's colours. But taking out any one addition -- the
/// light split, the shoulder, the glow in the fog -- saves at most a tenth
/// of a millisecond of the seven tenths: the price does not add up from
/// its parts. Making each part cheaper (no divide in the split, no `exp`
/// in the shoulder or the glow, the sun's bearing worked out once a frame)
/// moved nothing measurable. Written down so the next attempt starts from
/// the compiler's side -- what `shade_lit`, called from four entry points,
/// becomes once it grows -- rather than from the arithmetic again.
///
/// A phone was never going to start anywhere else: nobody has measured
/// it there, and the phone is where arithmetic per pixel was already
/// found to be dear.
///
/// **Two steps by the clock, three by eye** (re-measured while the
/// graphics presets were being laid out, because a preset that spends a
/// step has to know what the step costs). `what_the_lighting_costs` over
/// the forest at 1920x1080 with four samples on a GTX 1050 Ti, the median
/// frame of each row:
///
/// ```text
///                        simple   balanced   high
/// into the sunset, noon  13.542   14.381     14.408
/// into the sunset, dusk  13.514   14.405     14.402
/// sun behind, noon       13.407   14.186     14.221
/// sun behind, dusk       13.376   14.200     14.206
/// ...the same, shadowed  22.684   23.097     23.213
/// ```
///
/// Simple to Balanced is 0.78-0.89 ms, six per cent, in every view and at
/// every hour -- a step, and the reason this default is Simple. **Balanced
/// to High is not a step by the clock**: 0.03 ms at most and negative in
/// one of the four, which is noise on a 13.4 ms frame. With shadows on it
/// is 0.1-0.2 ms, which is the extra filter taps and is still under one
/// per cent. What High buys is the halo round a low sun and a softer
/// shadow edge, and those are looked at rather than timed
/// (`what_the_lighting_looks_like`). Written down so that nobody prices
/// the top step again from the note above, which was taken over a savanna
/// on a different day and says 0.16-0.68 ms for the *first* step.
pub fn default_quality() -> Quality {
    Quality::Simple
}

impl Default for Quality {
    fn default() -> Self {
        default_quality()
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Simple compiles the text it was given, borrowed; every other step
    /// rewrites the one line, and Vivid the second line too where there is
    /// one -- a shader with no Vivid line is handed back levelled only.
    #[test]
    fn each_step_rewrites_its_lines_and_simple_rewrites_nothing() {
        let source = format!("{SWITCH}\n{VIVID_SWITCH}\n");
        assert!(matches!(Quality::Simple.specialise(&source), Cow::Borrowed(_)));
        assert_eq!(Quality::Balanced.specialise(&source), format!("const LIGHTING: u32 = 1u;\n{VIVID_SWITCH}\n"));
        assert_eq!(Quality::Vivid.specialise(&source), format!("const LIGHTING: u32 = 1u;\n{VIVID_ON}\n"));
        assert_eq!(Quality::High.specialise(&source), format!("const LIGHTING: u32 = 2u;\n{VIVID_SWITCH}\n"));
        assert_eq!(Quality::Vivid.specialise(SWITCH), "const LIGHTING: u32 = 1u;");
    }
}
