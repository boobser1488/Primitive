//! Bad Engine's interface: everything a player reads, clicks, taps or
//! types into, as geometry.
//!
//! | module     | what it owns                                              |
//! |------------|-----------------------------------------------------------|
//! | `widgets`  | `Painter`, `Layout`, `Rect`, `Theme`: panels, buttons, rows, fields and text, and the inverse of every one of them |
//! | `font`     | a bitmap font's cell, the decoding of its sheet, and where each glyph sits in the texture array (`FontAtlas`) |
//! | `field`    | one editable line of text: a caret, a selection, words     |
//! | `ime`      | a phone's input method and the game's field, kept in step |
//! | `input`    | which keys are held, and which went down this frame       |
//! | `keybinds` | which key means which of a game's actions, stored by name |
//! | `style`    | the style sheet: sizes, inks and materials as roles, overrides by element |
//! | `snapshot` | the vertex list painted on the CPU (feature `snapshot`)   |
//!
//! ## One vertex, one list, one draw call
//!
//! Every screen emits [`UiVertex`] into one list, so the whole interface
//! is a single draw call through a single pipeline: no second shader, no
//! second buffer, no second set of blend state to keep in step. A quad is
//! six vertices; a flat one carries [`UNTEXTURED`] and is its tint, and a
//! textured one names a layer of the texture array the world is drawn
//! from -- a glyph, a mark, an icon.
//!
//! ## What a game brings, and what it keeps
//!
//! The pictures are the game's: the font sheet is handed to
//! [`font::Font::decode`], the style sheet to [`style::set_builtin`], and
//! where the interface's own pictures landed in the texture array to
//! [`widgets::publish_skin`] -- with whether a finger rather than a mouse
//! is what points at the screen ([`widgets::publish_primary_hand`]).
//! Everything that *means* something -- a menu, a pack, a chest, which
//! actions there are to bind -- is the game's, built out of what is here.
//! Nothing here decides anything: a widget answers geometry, and a hit
//! test answers what was pressed.

pub mod field;
pub mod font;
pub mod ime;
pub mod input;
pub mod keybinds;
#[cfg(feature = "snapshot")]
pub mod snapshot;
pub mod style;
pub mod widgets;

/// This crate's fingerprint, as compiled into whoever links it: a hash of
/// its own source, features, target and compiler, worked out by the build
/// script every Bad Engine crate shares (`bad_engine_core/abi_stamp.rs`).
/// A game folds it into the number its native mods are checked against,
/// because a layout that moved in here moves under a mod too.
pub const FINGERPRINT: u64 = match u64::from_str_radix(env!("BAD_ENGINE_ABI_FINGERPRINT"), 16) {
    Ok(number) => number,
    Err(_) => panic!("the build script writes sixteen hex digits"),
};

use bytemuck::{Pod, Zeroable};

/// One corner of one quad of the interface.
///
/// Laid out in memory as it is uploaded: the vertex buffer's stride is
/// `size_of::<UiVertex>()` and the attribute offsets are these fields in
/// this order, so reordering them is a different picture with nothing to
/// say so.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct UiVertex {
    /// In interface space: y in -1..1 up the window, x in -aspect..aspect.
    pub position: [f32; 2],
    pub uv: [f32; 2],
    /// [`UNTEXTURED`] draws flat `tint` instead of sampling -- used for
    /// panels, frames, cells and the selection box.
    pub tex_layer: u32,
    pub tint: [f32; 4],
}

/// The layer a flat quad carries: no texture array is ever this deep, so
/// no picture can be mistaken for it. The interface's shader has to say
/// the same number.
pub const UNTEXTURED: u32 = u32::MAX;
