//! **The sky's shader, and what a game hands it**: `sky.wgsl` -- the
//! gradient, the sun and its glare, the moon, the stars and their band, the
//! cloud deck and the marched volume, the water's picture of the sky -- and
//! the look it is specialised with before it is compiled. Plan coupling
//! **g**, moved at Bad Engine step 8b-2b.
//!
//! ## What is a game's, and how it gets in
//!
//! Two things in the file were never the engine's to ship:
//!
//! * **The moon's face** -- sixteen packed rows of a picture, which is art
//!   (plan section 0). The file carries a plain disc; a game hands its rows
//!   ([`SkyLook::moon_rows`]).
//! * **The colour grade** -- eight numbers of a game's look and the argument
//!   for each, which a game carries in every shader that writes its world and
//!   holds byte for byte equal across them (`grade::shared_block`). The file
//!   carries an empty grade; a game hands its whole block
//!   ([`SkyLook::grade`]), so its sky and its terrain go through the same
//!   function and meet at the fog's end without a line.
//!
//! [`SkyLook::wgsl`] writes both in with [`crate::wgsl`]. What it returns is
//! the text the pipeline compiles, after a game's own rewrites on top (its
//! lighting step's `LIGHTING`, its grade switch, which cloud the glare asks
//! about -- each a `const` line this file declares).
//!
//! Weighed:
//!
//! * **A uniform for the look**, filled once. Every fragment of the most
//!   expensive pass in the frame (`sky_blit.wgsl` says how expensive) would
//!   load sixteen more words, and a picture would be a binding -- a texture
//!   unit the phone path counts.
//! * **The game keeping the whole file**, as it did until 8b-2b. Then the
//!   engine's renderer could not draw a sky without a game's text, and the
//!   game would carry two thousand lines of the engine's arithmetic to own
//!   seventeen numbers.
//! * **The look substituted into the engine's text** -- chosen, the way the
//!   atlas's fetch is (`atlas::AtlasSplit::specialise`): one rewrite at
//!   pipeline creation, and the module compiled is the module a hand-edited
//!   file would have been.
//!
//! **What is still in the text and is arguably look**: the named colours of
//! the moon, its halo, the earthshine, the airglow, a meteor and the band,
//! and the colours written inline in the deck's tones and the clear sky.
//! They are numbers rather than pictures, and any named one can be handed
//! in by [`crate::wgsl::set_value`] already; hoisting the inline ones into
//! names changes how the shader is written, which is a change to be priced
//! against a game's golden frames on its own, not inside a move.

// The marker lines of the grade block, as a game's shaders carry them.
use crate::grade::{GRADE_FROM, GRADE_TO};

/// The sky's WGSL as this crate ships it: a plain-disc moon and no grade.
pub const SKY_WGSL: &str = include_str!("sky.wgsl");

/// The moon this crate ships: every pixel the middle tone, two bits a pixel.
pub const PLAIN_MOON: [u32; 16] = [0xaaaa_aaaa; 16];

/// What a game hands the sky's shader. `Default` is the engine's own sky:
/// a plain moon, ungraded.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkyLook<'a> {
    /// The game's grade block, from its own `GRADE_FROM` line up to (not
    /// including) its `GRADE_TO` -- `grade::shared_block` of its terrain
    /// shader. `None`: the sky is drawn ungraded.
    pub grade: Option<&'a str>,
    /// The moon's face, sixteen rows of sixteen two-bit pixels, the
    /// leftmost pixel in the lowest bits, 0 the darkest sea and 3 a bright
    /// crater. `None`: [`PLAIN_MOON`].
    pub moon_rows: Option<[u32; 16]>,
}

impl SkyLook<'_> {
    /// The sky's WGSL with this look written in.
    pub fn wgsl(&self) -> String {
        let mut text = SKY_WGSL.to_string();
        if let Some(block) = self.grade {
            text = crate::wgsl::splice(&text, GRADE_FROM, GRADE_TO, block);
        }
        if let Some(rows) = self.moon_rows {
            text = crate::wgsl::set_value(&text, "MOON_ROWS", &moon_rows_wgsl(&rows));
        }
        text
    }
}

/// The rows as the array literal the shader declares them with, written
/// the way they always were in the file (`0x%08xu`, comma and space).
pub fn moon_rows_wgsl(rows: &[u32; 16]) -> String {
    let words: Vec<String> = rows.iter().map(|row| format!("0x{row:08x}u")).collect();
    format!("array<u32, 16>({})", words.join(", "))
}

#[cfg(test)]
#[path = "sky_shader_tests.rs"]
mod tests;
