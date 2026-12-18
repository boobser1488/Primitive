//! The game's font: `assets/fonts/primitive.png`, and the one copy of it
//! the process draws with.
//!
//! The cell, the order of the glyphs, the decoding of a sheet and where a
//! glyph lands in the texture array are Bad Engine's (`bad_engine_ui::font`,
//! re-exported here under the names every caller already used). What is
//! left is what is the game's: **the picture** -- the letters are its
//! art, drawn by `tools/textures/draw_font.py` and under the game's asset licence --
//! and the decision of which copy wins, a file in the assets folder or the
//! one compiled into the binary.
//!
//! `glyph` stays a free function on purpose. Half the interface's tools
//! reach for a letter without a handle to anything -- the atlas builder,
//! the layout dumps, the offscreen pictures -- so the font is decoded once
//! for the process and kept here, and the engine is handed it wherever it
//! needs one (`ui::preview`'s pictures, `texture::glyph_sheet`).

use std::path::Path;
use std::sync::OnceLock;

pub use bad_engine_ui::font::*;

/// The decoded sheet, once for the process.
static SHEET: OnceLock<Font> = OnceLock::new();

/// Prefer the font in an assets folder over the one in the binary.
///
/// The same bargain every block texture gets -- a file on disk replaces
/// the built-in copy, so a pack can bring its own letters -- and it is
/// worth saying why it needs a call at all when a texture needs none.
/// `glyph` is a free function that half the interface reaches for
/// without a handle to anything, so there is nowhere to hang a path;
/// the loader hands one over instead, once, before the atlas is built.
///
/// **A sheet that is the wrong shape is refused rather than used.** A
/// picture with too few cells would leave the last letters of the
/// Polish alphabet as boxes, and a picture of the wrong width would read
/// every glyph off the middle of two others -- both of which look like
/// the game is broken rather than like the font is. It says so on
/// stderr and keeps the font it already had. A pack carrying the old
/// six-by-nine sheet is that case, and is told so.
///
/// Called after the first character has been drawn, this does nothing
/// but complain: the table is fixed for the life of the process, and a
/// font that changed halfway through would be worse than either.
pub fn use_assets_dir(assets_dir: &Path) {
    let path = assets_dir.join("fonts").join(SHEET_FILE);
    if !path.is_file() {
        return;
    }
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("warning: {} could not be read ({e}); using the built-in font", path.display());
            return;
        }
    };
    let sheet = match Font::decode(&bytes) {
        Ok(sheet) => sheet,
        Err(e) => {
            eprintln!("warning: {} is not a font sheet ({e}); using the built-in font", path.display());
            return;
        }
    };
    if SHEET.set(sheet).is_err() {
        eprintln!(
            "warning: text was drawn before {} was found, so the font in the binary is the \
             one on screen",
            path.display()
        );
    }
}

/// The name of the font file, inside `assets/fonts/`.
///
/// ASCII, and that is a hard requirement rather than a habit: an asset
/// in an APK is opened through `AAssetManager_open`, which takes a C
/// string, and the packaging script skips anything it cannot name that
/// way -- so a font called `шрифт.png` would simply not be on the phone.
pub const SHEET_FILE: &str = "primitive.png";

/// The font, decoded once.
///
/// A sheet that will not decode leaves this empty, and an empty table
/// draws every character as the missing-glyph box -- which is a menu
/// full of rectangles, and therefore a bug report, rather than a menu
/// full of nothing.
pub fn sheet() -> &'static Font {
    SHEET.get_or_init(|| match Font::decode(EMBEDDED_SHEET) {
        Ok(sheet) => sheet,
        Err(e) => {
            eprintln!("the font compiled into this build will not decode ({e})");
            Font::boxes()
        }
    })
}

/// The font sheet, compiled in, so the game is still one file.
const EMBEDDED_SHEET: &[u8] = crate::embedded::FONT_SHEET;

/// Rows for one character of the game's font, or the missing-glyph box.
/// See `Font::glyph`.
pub fn glyph(c: char) -> Rows {
    sheet().glyph(c)
}

/// A sheet read as the list of glyphs it draws, one per character of
/// `ORDER` -- what the tests of the sheet itself look at.
#[cfg(test)]
fn decode_sheet(bytes: &[u8]) -> anyhow::Result<Vec<Rows>> {
    let font = Font::decode(bytes)?;
    Ok(ORDER.chars().map(|c| font.glyph(c)).collect())
}

#[cfg(test)]
#[path = "font_tests.rs"]
mod tests;
