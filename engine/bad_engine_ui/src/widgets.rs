//! Screen-space widgets: panels, buttons, text fields and text.
//!
//! Everything here emits `UiVertex`, so the menus, the pause screen
//! and the debug panel all go through the one UI pipeline the hotbar
//! already uses. No second shader, no second buffer, no second set of
//! blend state to keep in sync.
//!
//! ## Coordinates
//!
//! The UI vertex shader divides x by the viewport aspect, so geometry is
//! authored as if the window were square and one unit tall from centre
//! to edge:
//!
//! ```text
//!   y:  +1 top ... -1 bottom          (always)
//!   x:  -aspect ... +aspect           (so ±1 is a screen height wide)
//! ```
//!
//! The consequence worth remembering is that widths are in units of
//! *screen height*, not width: a panel 1.5 wide stays the same physical
//! size when the window is made wider, which is what you want -- a menu
//! that stretches to fill an ultrawide monitor is unreadable.
//!
//! `cursor_to_ui` is the exact inverse of that mapping, and is what makes
//! the mouse land where the player sees the button.
//!
//! ## Why quads for text
//!
//! One quad per lit pixel of the 6x9 bitmap font. Wasteful in the
//! abstract and completely irrelevant here: a full screen of menu text is
//! a few thousand triangles, drawn once per frame, on a screen that
//! mostly isn't drawing a world. It buys us text with no font file to
//! ship, no glyph atlas to pack and no dependency to add.
//!
//! # The seven rules this interface is held to
//!
//! Written down after a pass that rendered every screen at four window
//! shapes in two languages and looked at the pictures. The player's own
//! verdict on what was there was two words long, and every one of these
//! rules names a specific thing in those pictures that earned it. They
//! are here rather than in a document because a rule nobody trips over
//! while editing is a rule that lasts one release.
//!
//! **1. Use the room.** A screen is drawn as large as the glass allows
//! *before* anybody is asked to change a setting. This was the single
//! worst thing in the audit: at 1280x720 the pack was a 710x310 postage
//! stamp in the middle of an empty window, the hearth 400x510, and the
//! anvil's job list 445x380 -- a quarter of the screen each, at the
//! smallest legible size the font has, with the other three quarters
//! carrying nothing. [`Layout::fit`] used to answer `requested`, which
//! is 1.0 until a player finds INTERFACE SIZE; it now answers the room.
//! The setting multiplies from there, so it is still live in both
//! directions.
//!
//! **2. A panel is sized to what is in it, never to the worst case.**
//! The anvil offers two jobs and drew a list eight rows tall, so the
//! common case was a panel with a hole in it. A screen whose furniture
//! is a function of its contents cannot have a hole.
//!
//! **3. One colour scale, and a meter owns its hue everywhere it is
//! drawn.** The HUD had seven strips in four blues and three ambers --
//! stamina, breath, water and rest were the same blue at a glance, and
//! food, thirst-warning and warmth the same brown -- which is what
//! turned the stack into a barcode. Worse, the health page of the pack
//! drew the same seven gauges in a *fourth* language, green/yellow/pink
//! by level, so nothing on one screen could be matched to anything on
//! the other. See `hud::METER_INK`: one table, read by both.
//!
//! **4. One mark for one thing, and the mark shows the thing itself.**
//! A heart is health on the HUD, in the legend and on the health page.
//! A picture drawn twice is a picture that stops agreeing with itself.
//!
//! **5. One spacing scale.** Air between things comes from this file --
//! [`BEVEL`], [`SHADOW_OFFSET`], the pads a screen derives from its own
//! cell -- not from a number picked by eye at the call site. Two
//! screens with different margins read as two programs.
//!
//! **6. One way out.** Escape, the key that opened it, or a tap beside
//! the panel. No screen gets a close button of its own that the others
//! do not have, because a control that exists on one screen and not the
//! next is a control a player has to look for every time.
//!
//! **7. Anything that hit-tests is the exact inverse of what draws
//! it.** Not a style note: the interface is authored in its own space
//! and then multiplied, so a hit test written independently of the
//! drawing is a panel that looks right and answers in the wrong place.
//! Every rect here has one function that both halves call, and a test
//! that says so.
//!
//! What is deliberately *not* a rule: prettiness that costs a reading.
//! Nothing here is decorative. A bevel is there so a raised thing reads
//! as pressable; a well is there so a figure over the world can be read
//! at all (`hud::READOUT_WELL` measures 9.63:1 against 3.4:1 for the
//! same glyphs over stone).

use crate::font::{text_width, FontAtlas, ABOVE, CAP_HEIGHT, GLYPH_HEIGHT, GLYPH_SPACING, GLYPH_WIDTH};
use crate::{UiVertex, UNTEXTURED};

/// Height of one font pixel at scale 1.0.
///
/// **Three fifths of what it was, so that text stayed the size it was.**
/// The font went from a six-by-nine cell to sixteen by sixteen
/// (`engine::font`), with ten pixels to the advance where there had been
/// six. A font pixel of `0.0052 * 6 / 10` puts the advance at exactly the
/// old 0.0312 -- so every string measures what it measured, every label
/// that fitted its button fits it, every column of figures lines up where
/// it did, and not one layout in the game had to be told. The capitals
/// come out at eleven new pixels against seven old: 0.0343 against
/// 0.0364, a sixteenth shorter, and the x-height (eight of sixteen against
/// five of nine) a shade taller.
///
/// Rejected: matching the cap height instead. Every line would have been
/// six per cent wider, and the long Russian and Polish labels are exactly
/// the ones that were already fitted to their buttons with nothing to
/// spare (`fitted_scale`, `BUTTON_TEXT_FLOOR`) -- six per cent is the
/// difference between `ОДИНОЧНАЯ ИГРА` fitting and being shrunk.
///
/// A font pixel is now smaller than a screen pixel at the smallest sizes
/// on a 720-line window, which the old one never was: see `hotbar.wgsl`
/// for how a one-pixel stroke is kept from vanishing there.
pub const PIXEL: f32 = 0.0052 * 6.0 / 10.0;

/// How much of a settings row its buttons take up, measured from the
/// right edge.
///
/// Named here rather than repeated as a bare `0.26` in the screen and a
/// bare `0.30` in the row painter, which is what it was -- two numbers
/// that had to agree, four hundred lines apart, and the reading was
/// right-aligned against the wrong one. Everything that has to keep
/// clear of the buttons measures from this.
pub const CONTROL_COLUMN: f32 = 0.28;

/// Air either side of a button's label, so a fitted word does not sit
/// against the bevel.
fn button_text_pad() -> f32 {
    crate::style::style().space.button_text
}

/// How wide a button `height` tall has to be for `text` to be lettered at
/// the size [`Painter::button`] letters it at, with its air either side --
/// so a button sized by this never has its word shrunk to fit.
pub fn button_width_for(text: &str, height: f32) -> f32 {
    let scale = button_label_scale(Rect::new(0.0, 0.0, 1.0e3, height), text, 1.0);
    measure(text, scale) + button_text_pad() * 2.0
}

/// How far a button's label may shrink before it is left to overflow.
///
/// Two thirds. Below that a label stops being legible, and an unreadable
/// button is not an improvement on a slightly overfull one -- what it is
/// instead is a sign that the button wants to be wider, which is a
/// layout decision rather than something a text routine should make on
/// its own.
const BUTTON_TEXT_FLOOR: f32 = 0.66;

/// The button height the full-size label was chosen for.
///
/// A menu button -- `ГОТОВО`, `ПРОДОЛЖИТЬ` -- is this tall, and anything
/// shorter letters itself in proportion. That is what keeps a switch on
/// a settings row from being written at the size of a button that is
/// three times its height.
const BUTTON_DESIGN_HEIGHT: f32 = 0.100;

/// Vertical distance between consecutive lines of text at a given scale.
///
/// The full cell plus a little: the cell already includes the descender
/// rows, so consecutive lines cannot collide, and the extra is leading.
///
/// The leading is the sheet's (`[rhythm] leading`), so every screen's
/// lines stand the same distance apart -- see `ui::style`.
pub fn line_height(scale: f32) -> f32 {
    PIXEL * scale * (GLYPH_HEIGHT as f32 + crate::style::style().rhythm.leading)
}

/// The size a button letters `text` at on `rect`, at an interface `content`
/// scale: fitted to the width and capped by the height (see
/// `Painter::button`). Its own function so a screen that puts something else
/// on a button -- a picture beside the words -- can ask how wide the words
/// will be, rather than keeping a copy of this arithmetic that drifts.
pub fn button_label_scale(rect: Rect, text: &str, content: f32) -> f32 {
    let usable = (rect.width() - button_text_pad() * 2.0).max(0.0);
    // **Never under the smallest size the interface writes in** while the
    // button is tall enough to hold it. The floor was 0.55, under
    // `size::note()` -- so a desktop's short buttons (the pack's tabs, TIDY,
    // TAKE ALL) were lettered smaller than the tooltip beside them, a sixth
    // tier nobody chose; the pack's tab words came out smaller than the
    // caption over the grid under them. The height check keeps a switch on
    // a settings row from being written taller than itself.
    let holds = rect.height() * 0.8 / (PIXEL * crate::font::GLYPH_HEIGHT as f32);
    let floor = size::note().min(holds).max(0.55);
    let tall_enough = (rect.height() / BUTTON_DESIGN_HEIGHT).max(floor).min(content.max(floor));
    fitted_scale(text, tall_enough, usable, BUTTON_TEXT_FLOOR)
}

/// The words a button is lettered with, and the size: [`button_label_scale`],
/// and then shortened with `..` if even at the smallest size it allows
/// they are wider than the button.
///
/// **A label never runs out of its button.** `button_label_scale` shrinks
/// a word to two thirds and then gives up and lets it overflow, on the
/// argument that an overfull button is a layout decision. The sweep
/// (`ui::overflow_tests`) found what that decision looks like at the ends
/// of the interface-size range: `RESET TO DEFAULTS` written across the
/// buttons either side of its own. A shortened word says less than a
/// whole one and covers nothing.
pub fn button_words(rect: Rect, text: &str, content: f32) -> (String, f32) {
    let scale = button_label_scale(rect, text, content);
    let usable = (rect.width() - button_text_pad() * 2.0).max(0.0);
    if measure(text, scale) <= usable {
        return (text.to_string(), scale);
    }
    (fit(text, scale, usable), scale)
}

/// How far the pen advances over a string -- what to use for laying out
/// and for fitting text into a box.
pub fn measure(text: &str, scale: f32) -> f32 {
    text_width(text) as f32 * PIXEL * scale
}

/// The width text actually occupies: the advance less the blank column
/// the last glyph carries on its right.
///
/// This is what centring uses. Centring on the raw advance puts every
/// line half a pixel left of where it belongs, because that trailing gap
/// gets counted as part of the word.
///
/// It is deliberately still a whole number of cells rather than the
/// exact extent of the lit pixels. Measuring the ink would centre
/// "PLAY" and "PLAY!" differently by a pixel or two, and in a column of
/// buttons that reads as the labels being slightly crooked -- a fixed
/// grid staying on its grid looks better than each label being
/// individually perfect.
pub fn ink_width(text: &str, scale: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    (measure(text, scale) - PIXEL * scale * 1_f32).max(0.0)
}

/// Height of one glyph cell, descender rows included.
///
/// This, not the cap height, is what a line of text needs vertically:
/// centring uses the cap height because that is what the eye reads as
/// the text, but a box has to hold the whole cell or the tails of
/// `g j p q y` hang out of it.
///
/// `const` so that a layout can be *derived* from it rather than
/// measured by eye: the HUD's notice plate is placed above a stack of
/// meters whose height is a sum of constants, and the plate's own
/// height is one of the terms. See `hud::NOTICE_Y`.
pub const fn cell_height(scale: f32) -> f32 {
    PIXEL * scale * GLYPH_HEIGHT as f32
}

/// The largest scale at or below `wanted` at which `text` fits
/// `max_width`.
///
/// **What every box with writing in it should be asking**, and until now
/// nothing did: `button` drew its label at a fixed size whatever the
/// button was, so a long word simply ran out of both ends of it. That is
/// invisible in English -- `DONE`, `BACK`, `PLAY` -- and immediate in
/// Russian, where the same words are `ГОТОВО`, `НАЗАД` and `ВКЛ/ВЫКЛ`.
/// The switch label was half again wider than the switch.
///
/// Shrinking rather than truncating, because these are *labels* and a
/// truncated one (`ВКЛ/ВЫ..`) says less than a small one. `floor` is
/// where it gives up and lets the text overflow: below about two thirds
/// a label stops being legible, and a button nobody can read is not an
/// improvement on a button that is slightly too full.
pub fn fitted_scale(text: &str, wanted: f32, max_width: f32, floor: f32) -> f32 {
    if max_width <= 0.0 || text.is_empty() {
        return wanted;
    }
    let needed = measure(text, wanted);
    if needed <= max_width {
        return wanted;
    }
    (wanted * max_width / needed).max(wanted * floor)
}

/// Shortens `text` until it fits `max_width`, ending in `..`.
///
/// Visibly truncated rather than merely clipped: a name that just stops
/// looks like the name, and the player has no way to tell that the
/// server they are looking at is not the one they meant.
pub fn fit(text: &str, scale: f32, max_width: f32) -> String {
    if measure(text, scale) <= max_width {
        return text.to_string();
    }
    const ELLIPSIS: &str = "..";
    let budget = max_width - measure(ELLIPSIS, scale);
    if budget <= 0.0 {
        return String::new();
    }
    let per_char = PIXEL * scale * (GLYPH_WIDTH + GLYPH_SPACING) as f32;
    let keep = (budget / per_char).floor().max(0.0) as usize;
    let mut out: String = text.chars().take(keep).collect();
    out.push_str(ELLIPSIS);
    out
}

/// A line that has to fit `room`: shrunk to seven tenths of `wanted`,
/// then shortened with `..` -- the size and the words to write it at.
///
/// **For text that is not a label and still has an edge to keep to**: a
/// world's name on the delete question, a server's address on the
/// failure screen, a help line under a form. Each was written at its
/// size whatever it said, and the sweep (`ui::overflow_tests`) found
/// them off both sides of a 4:3 window at a large interface size.
pub fn fit_line(text: &str, wanted: f32, room: f32) -> (String, f32) {
    let scale = fitted_scale(text, wanted, room, 0.7);
    (fit(text, scale, room), scale)
}

/// `text` broken into lines no wider than `room` at `scale`.
///
/// [`wrap`] counts characters, which is right for a fixed column and
/// wrong for a line whose size the interface setting changes: the
/// failure screen's reason wrapped at fifty-two characters ran off a
/// squarer window at a large size.
pub fn wrap_to(text: &str, scale: f32, room: f32) -> Vec<String> {
    let advance = PIXEL * scale * (GLYPH_WIDTH + GLYPH_SPACING) as f32;
    let columns = (room / advance).floor().max(8.0) as usize;
    wrap(text, columns)
}

// ---- the palette ----
//
// **Charcoal: a flat warm near-black, hairlines, one amber.** This file
// has been a dark translucent sheet with a gradient (read as an
// application laid over the game), a pale stone slab with a bevel (a
// wall of grey over a dark world), and stone, hide and clay pictures
// sliced nine ways (grain under every word). What it is now is what the
// survival games that are not criticised for their interface converge
// on -- Valheim first -- and it is written out with the rejected three
// in `ui::style`, "Charcoal".
//
// One `Theme` carried by the painter rather than sets of widgets: every
// screen calls the same `panel`, `button` and `field`, and what differs
// between the two themes (charcoal, and parchment for a sheet that asks
// for it) is colours.

/// What a painter is drawing with.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub panel: [f32; 4],
    /// A panel's hairline edge (and a rule's), and a shadow's dark.
    pub light: [f32; 4],
    pub dark: [f32; 4],
    /// A recess (a slot, a groove), and its edge.
    pub well: [f32; 4],
    pub well_dark: [f32; 4],
    pub well_light: [f32; 4],
    pub button: [f32; 4],
    pub button_hover: [f32; 4],
    /// The floor a group of slots stands on: a band a shade under the
    /// panel, with no line round it, so the pack's body, belongings and
    /// recipes read as three places without three more frames.
    pub tray: [f32; 4],
    pub disabled: [f32; 4],
    pub field: [f32; 4],
    pub row: [f32; 4],
    pub row_selected: [f32; 4],
    /// What is written on it, and the quieter version.
    pub ink: [f32; 4],
    pub ink_dim: [f32; 4],
    /// The one colour that is not grey: a heading, a chosen row, a full
    /// stack.
    pub accent: [f32; 4],
    /// The outline of a thing that can be pressed, and the same thing
    /// with the pointer on it.
    ///
    /// **What tells a button from the panel under it.** The textured
    /// skins said it with a raised picture and a material of its own
    /// (terracotta, on the stone); this says it with a line at 3:1
    /// against the panel, which is what WCAG 1.4.11 asks of a control's
    /// boundary and what a thumb finds in daylight.
    pub edge: [f32; 4],
    pub edge_hover: [f32; 4],
}

impl Theme {
    /// This theme with its writing taken from the style sheet: the
    /// surfaces are the theme's, the inks are the sheet's roles.
    ///
    /// **Why the inks moved and the surfaces did not.** The audit found
    /// three near-whites for one job -- the stone's ink, the menu's ink
    /// and `TEXT` -- and two quiet inks, one warm and one blue. A player
    /// reads them as three programs. The surfaces are different on
    /// purpose (`Theme`'s own note) and each was chosen backwards from a
    /// contrast; the writing on them is one role and is now one colour.
    pub fn styled(self) -> Theme {
        use crate::style::{ink_on, Ink};
        let light = self.is_light();
        Theme {
            ink: ink_on(Ink::Text, light),
            ink_dim: ink_on(Ink::Faded, light),
            accent: ink_on(Ink::Accent, light),
            ..self
        }
    }

    /// Whether this is a surface dark writing goes on -- paper -- rather
    /// than one light writing goes on, which is every other material.
    ///
    /// By the panel's luminance, at the point where pale ink and dark ink
    /// on it would read equally well: a material is light or dark by what
    /// it *does* to the writing, not by a flag someone has to remember to
    /// set when they add one.
    pub fn is_light(&self) -> bool {
        let [r, g, b, _] = self.panel;
        0.2126 * r + 0.7152 * g + 0.0722 * b > 0.18
    }

    /// **Paper, for things to read**: the journal, the map, a server's
    /// window. The only light material, so the only one written in dark
    /// ink -- see [`Theme::is_light`] and `style::ink_on`.
    ///
    /// Parchment rather than white: a white page in a dark world is a
    /// glare, and a page the colour of tanned skin is what a stone-age
    /// page was. Nothing ships on it (`[material]` is charcoal
    /// everywhere); a sheet may still ask for it. Each surface is a step darker
    /// than the one it is cut into, so a slot still reads as a recess;
    /// every one is measured against the dark inks in
    /// `every_material_carries_its_writing_at_body_contrast`.
    pub const PAPER: Theme = Theme {
        panel: [0.600, 0.500, 0.340, 1.0],
        light: [0.820, 0.730, 0.540, 1.0],
        dark: [0.300, 0.230, 0.140, 1.0],
        well: [0.520, 0.430, 0.290, 1.0],
        well_dark: [0.330, 0.260, 0.160, 1.0],
        well_light: [0.760, 0.670, 0.480, 1.0],
        button: [0.540, 0.450, 0.300, 1.0],
        button_hover: [0.640, 0.550, 0.390, 1.0],
        tray: [0.560, 0.465, 0.315, 1.0],
        disabled: [0.500, 0.440, 0.340, 1.0],
        field: [0.680, 0.590, 0.430, 1.0],
        row: [0.570, 0.475, 0.320, 1.0],
        row_selected: [0.500, 0.550, 0.340, 1.0],
        ink: [0.022, 0.014, 0.008, 1.0],
        ink_dim: [0.075, 0.055, 0.035, 1.0],
        accent: [0.160, 0.022, 0.004, 1.0],
        // A dark outline on a light page, for the same 3:1 a charcoal
        // button's pale one makes on the dark.
        edge: [0.330, 0.260, 0.160, 1.0],
        edge_hover: [0.220, 0.170, 0.100, 1.0],
    };

    /// **Charcoal: what the whole interface wears.** A flat warm
    /// near-black, a little see-through over the world, hairline edges,
    /// pale writing and one amber. See `ui::style`, "Charcoal", for why
    /// this replaced the stone and the clay.
    ///
    /// Every number is an sRGB hex from that palette, held linear:
    /// panel `#1b1917` at 88% (Valheim's panels are about 85%: the
    /// world shows through without a single word losing 4.5:1 over
    /// snow), its edge `#3d3935`; a recess `#121110`
    /// with an edge `#2f2b28`; a button `#2a2724` outlined in `#736b62`
    /// (3.35:1 against the panel, over the 3:1 a control's boundary is
    /// owed), `#37332f` and `#9a9187` under the pointer; a chosen tab or
    /// row `#3a2f1e`, the amber's own brown. Writing: cream `#ede6d6`
    /// (14:1 on the panel), grey-beige `#c4bcae` (9.3:1), the amber
    /// `#e8a33a` (8.1:1).
    ///
    /// **Only three depths**, and that is the rule rather than a
    /// shortage: the wallpaper, the panel, and a recess cut into it
    /// (slots, fields, grooves). A fourth -- the tray a group of slots
    /// stood in, the plaque behind a title -- was how the stone said
    /// "a different place", and it is what made every screen a quilt.
    /// Groups are told apart by a caption and a gap now.
    pub const CHARCOAL: Theme = Theme {
        panel: [0.0110, 0.0097, 0.0086, 0.88],
        light: [0.0467, 0.0409, 0.0356, 1.0],
        dark: [0.0030, 0.0027, 0.0024, 1.0],
        well: [0.0060, 0.0056, 0.0052, 1.0],
        well_dark: [0.0030, 0.0027, 0.0024, 1.0],
        well_light: [0.0284, 0.0242, 0.0212, 1.0],
        button: [0.0232, 0.0203, 0.0176, 1.0],
        button_hover: [0.0382, 0.0331, 0.0284, 1.0],
        tray: [0.0080, 0.0075, 0.0065, 1.0],
        disabled: [0.0137, 0.0123, 0.0110, 1.0],
        field: [0.0060, 0.0056, 0.0052, 1.0],
        row: [0.0152, 0.0137, 0.0116, 1.0],
        row_selected: [0.0423, 0.0284, 0.0130, 1.0],
        ink: [0.8469, 0.7913, 0.6724, 1.0],
        ink_dim: [0.5520, 0.5029, 0.4233, 1.0],
        accent: [0.8070, 0.3663, 0.0423, 1.0],
        edge: [0.1714, 0.1470, 0.1221, 1.0],
        edge_hover: [0.3231, 0.2831, 0.2423, 1.0],
    };
}

/// One screen pixel's worth of line on a flat theme, in interface units:
/// a 720-line window is 2.0 tall, so a pixel there is 0.0028.
///
/// **Not `SKIN_TEXEL`.** That is the grain the textured themes drew their
/// frames at, and a frame five thousandths wide around a settings row
/// is the "heavy border on everything" the owner's sheets showed. On a
/// phone 1220 lines tall this is under two pixels, which still reads as
/// one line rather than a stripe.
pub const HAIR: f32 = 0.003;

// ---------------------------------------------------------------- marks
//
// **The interface's pictures are marks now, and only marks.** For two
// releases every panel, slot, button, tab and groove was a picture --
// hide with a stitched channel, stone with a zigzag cut and a boss in
// each corner, boards of fired clay -- sliced nine ways and tiled. The
// owner's verdict on the last of them was "randomly stuck-on textures"
// and "neural-slop buttons", and it was right in the way that matters:
// every word in the game was written on grain. Seventeen pictures and
// the tool that drew them (`tools/draw_ui_skin.py`) are gone; every
// surface is a flat fill with a hairline (`Painter::flat_box`).
//
// What is left are pictures *of things*: the stomach, the drop and the
// heart beside the vitals, and the four pack tabs' marks. They are drawn
// whole, in their own colours (`Painter::mark`), never as a surface and
// never under writing.

/// One of the interface's own pictures, as a game numbers them.
///
/// **The game's list, and only its number here.** Which pictures there
/// are -- a stomach, a heart, a tab's mark -- is the game's art and the
/// game's enum; what the painter needs of one is where it is in the run
/// of pictures [`publish_skin`] was told about, so a picture's layer is
/// the skin's first layer plus this. The order is therefore the lookup,
/// and it has to be the order the game put the pictures into the texture
/// array: a picture inserted in the middle of one list and not the other
/// draws a heart where a tab's mark belongs, with nothing to say so --
/// which is why a game keeps a test holding the two together.
pub trait Mark: Copy {
    /// Where this picture is in the run, counting from nought.
    fn index(self) -> u32;
}

/// The room inside a cell that a stack's count may stand in: an eighth
/// of the cell off each side.
///
/// **What everything drawn *in* a slot is held to.** The eighth was the
/// lip of the slot picture (four of its thirty-two texels); the picture
/// is gone and the number is kept, because it is also the air that keeps
/// a count off the cell's hairline and off the amber ring of the square
/// in hand (`Painter::cell_ring`), which stands inside that eighth.
pub fn cell_inner(rect: Rect) -> Rect {
    const SHARE: f32 = 0.125;
    let (x, y) = (rect.width().abs() * SHARE, rect.height().abs() * SHARE);
    Rect::new(rect.x0 + x, rect.y0 + y, rect.x1 - x, rect.y1 - y)
}

/// One step of the interface's old pixel grid on the screen -- what a
/// font pixel was before the font went to sixteen by sixteen. Kept as
/// the unit the rule's band and a title's air are counted in, so those
/// two keep the heights every screen was laid out against.
pub const SKIN_TEXEL: f32 = 0.0052;

/// How far in from a panel's edge its contents stand.
///
/// **Public because it is what a screen has to clear.** It was the width
/// of the stitched frame; the frame is a hairline now and this is the
/// panel's padding -- thirty thousandths, `inventory_screen::PANEL_PAD`
/// exactly, which is the one pad (`[space] pad`) the interface keeps.
pub const PANEL_BORDER: f32 = 0.030;

/// The size a panel's title is written at.
///
/// Named because two other numbers are derived from it -- the band it
/// needs ([`title_band()`]) and the room the rule under it may not take.
pub fn title_scale() -> f32 {
    size::title()
}

/// How much height the rule under a title is given. The line itself is
/// a hairline ([`Painter::rule`]); the band it stands in is kept at four
/// steps so the title above it has the same air on every screen.
pub const RULE_THICKNESS: f32 = 4.0 * SKIN_TEXEL;

/// Air between the foot of a title and the rule under it: two steps,
/// so the rule is visibly a separate thing from the word rather than an
/// underscore.
fn title_air() -> f32 {
    crate::style::style().rhythm.title_air * SKIN_TEXEL
}

/// The shallowest header band that can hold a title.
///
/// **This is the number that was missing, and every panel in the game
/// was under it**: the title was centred in the whole band, rule
/// included, and the rule was drawn through the bottom fifth of
/// `ИНВЕНТАРЬ` ("текст inventory не правильно лежит"). `panel_header`
/// centres the title in the room *above* its rule, and a band shallower
/// than this has no such room to give.
pub fn title_band() -> f32 {
    PANEL_BORDER + cell_height(title_scale()) + title_air() + RULE_THICKNESS
}

/// What the game told the interface about itself: where its pictures are
/// in the texture array, and what points at it.
///
/// **The two things the widgets used to find out by reaching into the
/// game**, and the reason this is one value rather than two globals read
/// in two places. The first layer came from the texture loader's own
/// table of extra pictures; whether a finger is the pointer came from the
/// game's language module, which read it off the platform and an
/// environment switch. Both are facts the game has and the widgets need,
/// so the game says them once ([`publish_skin`], [`publish_primary_hand`])
/// and every painter and layout reads them from here.
///
/// `first_layer` is `None` until the atlas has been built, which is not a
/// fallback nobody meets: every test lays screens out without a graphics
/// card, and a mark with no picture falls back to the shape it had before
/// there were pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skin {
    /// The layer the game's first interface picture is on ([`Mark`]).
    pub first_layer: Option<u32>,
    /// What points at the interface: a mouse, or a finger on glass.
    pub primary_hand: Hand,
}

/// What points at the interface.
///
/// **One switch behind every adaptation to a phone**: how big a thing
/// worth tapping must be ([`tappable`], [`Layout::finger`]), whether the
/// on-screen keyboard has to be dodged ([`Layout::keyboard_top`]). A game
/// usually decides it once, at build time -- a desktop with a touchscreen
/// attached is still a desktop -- with a door left open so a phone's
/// layout can be looked at from a desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hand {
    /// A mouse and a keyboard. What the interface assumes until told.
    #[default]
    Pointer,
    /// A finger on glass.
    Finger,
}

impl Hand {
    /// Whether this is a finger.
    pub fn is_finger(self) -> bool {
        self == Hand::Finger
    }

    /// A finger if `touch`, else a pointer.
    pub fn from_touch(touch: bool) -> Hand {
        if touch {
            Hand::Finger
        } else {
            Hand::Pointer
        }
    }
}

/// The base layer, or [`NO_SKIN`] for "the atlas has not been built".
static SKIN_BASE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(NO_SKIN);

/// Whether the game said a finger is what points ([`publish_primary_hand`]).
static FINGER_PRIMARY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Not a layer: `UNTEXTURED` is what a flat quad carries, so no real
/// picture can ever be there.
const NO_SKIN: u32 = UNTEXTURED;

/// Says where the interface's pictures ended up. Called once, by the
/// game's texture loader, because that is the only place that knows; a
/// global rather than a parameter on every painter, because a painter
/// built without it would draw its marks as the old flat shapes beside
/// screens that did not.
pub fn publish_skin(base: u32) {
    SKIN_BASE.store(base, std::sync::atomic::Ordering::Relaxed);
}

/// Says what points at the interface. Called once by the game, **before
/// anything is laid out** -- a layout made before it is a desktop's layout
/// on a phone, with buttons under a finger's size and a text box under the
/// keyboard.
///
/// A global for [`publish_skin`]'s reason, and process-wide even in a test
/// binary: the game's answer is a fact about the build, the same on every
/// thread. A test that wants a phone asks for one on its own thread
/// ([`as_a_phone`], [`with_touch`]).
pub fn publish_primary_hand(hand: Hand) {
    FINGER_PRIMARY.store(hand.is_finger(), std::sync::atomic::Ordering::Relaxed);
}

/// The smallest thing a finger may be asked to press, in dp: the floor
/// Android's and Apple's guidance both put under a touch target, about
/// seven millimetres.
pub const MIN_TARGET_DP: f32 = 44.0;

/// The smallest cap height any writing on a phone may have, in dp: about
/// 1.35 mm.
///
/// **The cap height of the platforms' smallest text**, which is where a
/// floor for reading belongs: Android's 12 sp label and Apple's 11-12 pt
/// caption both have capitals of about 8.5 dp. Lower than that is the
/// size an operating system refuses to set its own words in. Not
/// higher, because a floor is for the smallest thing on the glass -- a
/// slot's count, a second line -- and the writing a player reads as
/// language is the body size, which comes out at about 11 dp (1.7 mm,
/// the capitals of 14-15 sp text) at the same growth.
pub const MIN_CAP_DP: f32 = 8.5;

/// How many dp one interface unit is on the window every screen was
/// authored on: a 720-line desktop at one pixel a dp. See
/// [`Layout::physical`].
pub const AUTHORED_UNIT_DP: f32 = 360.0;

/// Where a phone's interface-size setting starts, and therefore what it
/// means by "the physical size". See [`Layout::with_touch`].
pub const PHONE_DEFAULT_SIZE: f32 = 1.5;

/// The bottom of the interface-size setting, on every platform: what
/// `ClientSettings::sanitize` and [`Layout::for_skin`] clamp to.
pub const SMALLEST_SIZE: f32 = 0.5;

/// How much of its physical size a phone's interface is drawn at with the
/// setting at its bottom ([`SMALLEST_SIZE`]): a little over three quarters.
///
/// **The bottom third of the setting did nothing on a phone, and a player
/// said so** («интерфейс слишком большой даже на самом маленьком размере»).
/// Every step under the default was answered as the default
/// ([`Layout::with_touch`] took `max(1.0)` of the share), so from 0.5 to
/// 1.5 the reading moved and nothing on the glass did -- the setting was
/// inert exactly where a player who finds it too big goes looking.
///
/// **0.78, because of the writing.** The words a player reads as language
/// come out at about 11 dp of capitals at the physical size (see
/// [`MIN_CAP_DP`]); at 0.78 they are 8.6, just over the floor the
/// platforms' own smallest captions sit on. Lower, and the bottom of the
/// setting is a screen of words nobody can read, which is no smaller a
/// problem than words that are too big.
///
/// **What does not follow it, and why**: the things a finger presses keep
/// their own floors in dp whatever this says -- a menu row is never under
/// [`MIN_TARGET_DP`] ([`Layout::finger`]), nor a thumb control
/// (`platform::touch::half_px`), nor a square of the belt or of the pack.
/// So the bottom of the setting shrinks the writing, the panels, the air
/// and the gauges, and a finger's targets stop at a finger.
///
/// Rejected: **a lower clamp on the setting** (0.25, say) with the old
/// `max(1.0)` kept. The bottom of the range would still be dead, only
/// longer; and a desktop's 0.5 already means half its authored size, which
/// is as small as anything there can be read.
pub const PHONE_SMALLEST: f32 = 0.78;

/// How many times its physical size a phone draws the interface at when
/// the setting is `asked`: one at the default, a step bigger for each step
/// above it, and from the default down to the bottom of the setting an
/// even walk to [`PHONE_SMALLEST`] -- so every step of the setting, on a
/// phone, moves something.
///
/// The one answer for the menus ([`Layout::with_touch`]) and the HUD (the
/// game's `hud::phone_growth`), which used to spell the same `max(1.0)`
/// out twice.
pub fn phone_share(asked: f32) -> f32 {
    let asked = if asked.is_finite() { asked } else { PHONE_DEFAULT_SIZE };
    if asked >= PHONE_DEFAULT_SIZE {
        return asked / PHONE_DEFAULT_SIZE;
    }
    let below = ((PHONE_DEFAULT_SIZE - asked) / (PHONE_DEFAULT_SIZE - SMALLEST_SIZE)).clamp(0.0, 1.0);
    1.0 - below * (1.0 - PHONE_SMALLEST)
}

/// What a dp is on this window: dp per interface unit, as bits, or zero
/// for "the platform has not said".
static UNIT_DP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Says what a dp is on the window the interface is drawn into: how many
/// pixels one dp is (`px_per_dp`, the platform's scale factor -- Android's
/// density over 160) and how tall the window is in pixels.
///
/// Called by the game on every resize, because the second number changes
/// with the window and the first with the display it is on. **Before
/// this the interface could not say what a dp was at all**, so every size
/// meant for a finger was a fraction of the screen -- see
/// [`Layout::physical`] for what that cost.
///
/// One pixel a dp, which is what a platform that cannot answer reports,
/// is published like any other: a desktop's layout does not read it
/// unless a finger is the pointer.
pub fn publish_display(px_per_dp: f32, height_px: u32) {
    let unit = unit_dp_of(px_per_dp, height_px);
    UNIT_DP.store(unit.map_or(0, f32::to_bits), std::sync::atomic::Ordering::Relaxed);
}

/// dp per interface unit for a window this tall at this density: the
/// window is two units tall.
pub fn unit_dp_of(px_per_dp: f32, height_px: u32) -> Option<f32> {
    let unit = height_px as f32 / 2.0 / px_per_dp;
    (px_per_dp.is_finite() && px_per_dp > 0.0 && height_px > 0 && unit.is_finite()).then_some(unit)
}

// Set only by the tests (`as_a_display`), for the reason `PRETEND_TOUCH`
// is a thread-local: one test's pretend phone must not answer another's.
thread_local! {
    static PRETEND_UNIT_DP: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

fn published_unit_dp() -> Option<f32> {
    if let Some(pretend) = PRETEND_UNIT_DP.with(std::cell::Cell::get) {
        return Some(pretend);
    }
    match UNIT_DP.load(std::sync::atomic::Ordering::Relaxed) {
        0 => None,
        bits => Some(f32::from_bits(bits)),
    }
}

/// Runs `body` with every layout made on this thread told it is drawn on
/// a window of this density and height, restored afterwards.
#[cfg(any(test, feature = "test-support"))]
pub fn as_a_display<T>(px_per_dp: f32, height_px: u32, body: impl FnOnce() -> T) -> T {
    struct Restore(Option<f32>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRETEND_UNIT_DP.with(|cell| cell.set(self.0));
        }
    }
    let _restore = Restore(PRETEND_UNIT_DP.with(std::cell::Cell::get));
    PRETEND_UNIT_DP.with(|cell| cell.set(unit_dp_of(px_per_dp, height_px)));
    body()
}

/// Sets this thread's pretend display for good (a harness that draws
/// one phone a run). See [`as_a_display`].
#[cfg(any(test, feature = "test-support"))]
pub fn pretend_display(px_per_dp: f32, height_px: u32) {
    PRETEND_UNIT_DP.with(|cell| cell.set(unit_dp_of(px_per_dp, height_px)));
}

/// dp per interface unit on the published (or pretended) display, if any.
pub fn display_unit_dp() -> Option<f32> {
    published_unit_dp()
}

fn published_hand() -> Hand {
    Hand::from_touch(FINGER_PRIMARY.load(std::sync::atomic::Ordering::Relaxed))
}

/// What the painters are drawing with.
#[cfg(not(any(test, feature = "test-support")))]
pub fn skin() -> Skin {
    let first_layer = match SKIN_BASE.load(std::sync::atomic::Ordering::Relaxed) {
        NO_SKIN => None,
        base => Some(base),
    };
    Skin { first_layer, primary_hand: published_hand() }
}

/// **In a test binary the pictures are whatever the test asked for, and
/// nothing else** -- tests that build a real atlas publish the skin, and
/// reading the global here would make one test's pictures depend on the
/// order the others ran in.
#[cfg(any(test, feature = "test-support"))]
pub fn skin() -> Skin {
    let first_layer = match TEST_SKIN.with(|cell| cell.get()) {
        NO_SKIN => None,
        base => Some(base),
    };
    Skin { first_layer, primary_hand: published_hand() }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static TEST_SKIN: std::cell::Cell<u32> = const { std::cell::Cell::new(NO_SKIN) };
}

/// Draws the rest of *this thread* with the pictures at `base`.
#[cfg(any(test, feature = "test-support"))]
pub fn use_skin(base: u32) {
    TEST_SKIN.with(|cell| cell.set(base));
}

/// Runs `body` with the pictures at `base`.
#[cfg(any(test, feature = "test-support"))]
pub fn with_skin<T>(base: u32, body: impl FnOnce() -> T) -> T {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_SKIN.with(|cell| cell.set(self.0));
        }
    }
    let restore = Restore(TEST_SKIN.with(|cell| cell.replace(base)));
    let answer = body();
    drop(restore);
    answer
}

impl Skin {
    /// No pictures, and a mouse: the marks fall back to their flat shapes.
    pub const NONE: Skin = Skin { first_layer: None, primary_hand: Hand::Pointer };

    /// The pictures starting at `base`.
    pub fn at(base: u32) -> Skin {
        Skin { first_layer: Some(base), ..Skin::NONE }
    }

    /// The array layer a mark is on.
    pub fn layer(self, mark: impl Mark) -> Option<u32> {
        self.first_layer.map(|base| base + mark.index())
    }

    /// Where in the run of pictures a layer is, if it is at or past the
    /// first -- for the harnesses that turn a vertex list back into pixels
    /// without a graphics card, which know how long the run is.
    pub fn index_of(self, layer: u32) -> Option<u32> {
        layer.checked_sub(self.first_layer?)
    }
}

/// How thick a bevel is. Three pixels at a 720-tall window: the size a
/// bevel has been in this kind of interface since the first one.
pub const BEVEL: f32 = 0.008;

/// How far a panel's shadow is offset, down and to the right.
///
/// Public because it is the one thing a screen legitimately draws
/// *outside* its own panel, and the test that checks nothing else does
/// has to know about it.
pub const SHADOW_OFFSET: f32 = 0.010;

/// The material the world's screens are drawn in, as a constant -- for
/// the few colours that are needed where no painter is (`const` gauges,
/// the hotbar's cells).
///
/// **It has to be the sheet's `[material] world`**, and a constant cannot
/// read the sheet; `the_world_constant_is_the_material_the_sheet_ships`
/// holds the two together. These were `Theme::STONE`'s named outright,
/// so a sheet that moved the world to another material left the belt's
/// cells and the gauges' wells behind in the old one -- the "two
/// programs" the sheet exists to stop.
pub const WORLD: Theme = Theme::CHARCOAL;

/// A slot: a well *cut into* the stone, so its bevel runs the other way.
pub const WELL: [f32; 4] = WORLD.well;
pub const WELL_DARK: [f32; 4] = WORLD.well_dark;

// No `BUTTON` or `BUTTON_HOVER` here any more: the chest screen was their
// last reader, and it asks its painter's theme now, because a body is
// drawn in the pack's leather (`ChestScreen::is_carried`). A stone button
// named as a constant is a button that cannot follow its screen's material.

/// The shallow tray a group of slots stands in. See `Theme::tray`.
pub const TRAY: [f32; 4] = WORLD.tray;

// Something is wrong, and something is working (`ink::danger`,
// `ink::good`).
//
// **Lifted for the surfaces they are written on today, which are not
// the ones they were picked for.** `[0.62, 0.13, 0.13]` and
// `[0.16, 0.42, 0.11]` were a dark red and a dark green for printing
// on pale stone. Both skins went dark (`Theme::STONE`, `Theme::DARK`)
// and these stayed where they were. Measured on what they sit on now,
// the red came to 1.6:1 on a hearth's panel and 1.7:1 on a menu's,
// the green to 2.2:1 and 2.4:1 -- so the rack's "rain has stopped it",
// the kiln's "working", a stopped mod's name and "this cannot be
// undone" were lines that were on the screen and could not be read.
// Chat had already found this out and kept a red of its own for it
// (`chat::REFUSED`); every other screen was still using this one.
//
// A coral rather than a red, and that is the price rather than a taste:
// small text at 4.5:1 on the lightest surface it is printed on (a menu
// row) needs a luminance of about 0.78, and a colour that bright cannot
// also be a deep red. The hue is kept; the saturation is what gave. See
// `a_warning_and_an_all_clear_read_on_every_surface_they_are_printed_on`.

/// **The colours text is written in, by what they mean** -- read from
/// the style sheet (`[colour]` in `assets/ui/style.toml`).
///
/// These were eleven constants -- `TEXT`, `INK`, `NOTE_INK` and their
/// quieter twins among them -- of which three were near-whites a hair
/// apart and two were the quiet line in a warm grey and a blue one. The
/// reasons each was lifted to the value it had are in the history; what
/// the audit found was that a screen's body text was a different white
/// from the screen beside it, and the fix is one role per meaning.
///
/// Notes on the dark plate beside the pointer (`NOTE_*`) are the same
/// roles: the plate is the deepest surface the interface has, so
/// anything that reads on a panel reads on it.
pub mod ink {
    use crate::style::{self, Ink};
    /// Body text on the game's dark materials.
    pub fn text() -> [f32; 4] {
        style::ink(Ink::Text)
    }
    /// The quieter line.
    pub fn faded() -> [f32; 4] {
        style::ink(Ink::Faded)
    }
    /// A heading, a chosen row, a full stack.
    pub fn accent() -> [f32; 4] {
        style::ink(Ink::Accent)
    }
    /// Something is wrong. A coral, not a red: see the contrast tests.
    pub fn danger() -> [f32; 4] {
        style::ink(Ink::Danger)
    }
    /// Something is working.
    pub fn good() -> [f32; 4] {
        style::ink(Ink::Good)
    }
    /// The game's name over the wallpaper.
    pub fn gold() -> [f32; 4] {
        style::ink(Ink::Gold)
    }
}

/// The veil over the world behind a screen: the wallpaper's charcoal
/// (`#0f0e0d`) at 70%, warm like the panels on it.
pub const SCRIM: [f32; 4] = [0.0048, 0.0044, 0.0040, 0.70];

/// The one accent, as a constant for the few colours wanted where no
/// painter is (the belt's ring, a full stack). `Theme::CHARCOAL.accent`.
pub const ACCENT: [f32; 4] = Theme::CHARCOAL.accent;

// ---- the note beside the pointer ----
//
// See [`Painter::note`]. These were `inventory_screen`'s, and the
// reasoning on each of them is its own.

/// The plate a note is written on: the deepest recess the stone has.
///
/// **It was a blue-black** -- `[0.04, 0.05, 0.07]`, with a blue-grey
/// hairline round it -- and it was the one cold thing on a warm screen:
/// a chest is stone and wood and amber, and the note naming what was in
/// it was a scrap of the menu pasted over the top. The same darkness, a
/// shade under in fact, so every ink measured against it still clears;
/// the stone's cast and the stone's lit edge, so it reads as part of the
/// slab it is lying on.
pub const NOTE_BACK: [f32; 4] = [0.050, 0.043, 0.036, 0.97];
pub const NOTE_FRAME: [f32; 4] = WORLD.light;
/// The hairline round a note.
pub const NOTE_EDGE: f32 = 0.002;
/// A note is a second line about something else on the screen, so it is
/// written at the size every second line is. See [`size`].
pub fn note_scale() -> f32 {
    size::note()
}

/// **Every size any of the world's screens writes at, and there are
/// five.**
///
/// ## Why a scale at all
///
/// The player's words were "то слишком крупный, то наоборот" -- some of
/// it too big, some of it too small. He was right, and counting made
/// that embarrassing: the pack, the chests, the stations and the journal
/// between them wrote at 0.62, 0.66, 0.68, 0.72, 0.74, 0.75, 0.8, 0.82,
/// 0.85, 0.86, 0.9, 1.0, 1.3 -- thirteen sizes for five jobs, every one
/// of them a number somebody typed while looking at one screen. Two
/// captions over two grids on the same panel were 0.80 and 0.62, and a
/// wound line was whatever `fitted_scale` left of 0.74 after the
/// sentence, so a page of wounds was a page in four sizes.
///
/// A type scale is not decoration. Its whole job is that the *same kind
/// of thing* is the same size wherever it is drawn, so a player can tell
/// what a line is by looking at it rather than by reading it.
///
/// ## Why these five and not more
///
/// Each one names a job, and two jobs that cannot be told apart in a
/// sentence do not get two sizes. The gaps between them are wide enough
/// to read as different -- a tenth is not a size, it is a wobble, and
/// the old list was mostly wobbles.
///
/// ## What is deliberately not here
///
/// The HUD (`hud::NOTICE_SCALE` and its neighbours) and the menu write
/// at their own sizes and always have. They are different surfaces: the
/// HUD is read over a moving world at arm's length and the menu is the
/// only screen with no world behind it. What this scale governs is the
/// stone screens -- the pack, the containers, the stations, the journal
/// -- which are one visual thing and were drawn as several.
///
/// Fitting is still allowed and still right: `fitted_scale` takes one of
/// these as its ceiling and comes down only when a word genuinely will
/// not fit a column. What is not allowed is *starting* anywhere else.
///
/// ## Where the numbers are now
///
/// In `assets/ui/style.toml`, under `[type]` -- see `ui::style`. These
/// are functions rather than constants because the sheet is read at run
/// time and re-read when it changes. The reasons above are why the sheet
/// has these roles; the sheet is where their sizes are decided.
///
/// **Title is one role now, and it was two.** `size::TITLE` was 1.30
/// and the title `panel_header` wrote was a separate `title_scale()` of
/// 1.05, so the anvil's name stood a quarter taller than the pack's --
/// two screens of one game naming themselves in two sizes, found by the
/// style audit. Both read `Text::Title`.
pub mod size {
    /// The one word naming a screen or a pane: `INVENTORY`, `BRONZE
    /// AGE`. There is one of these on a screen, and it is the only text
    /// bigger than the writing under it.
    pub fn title() -> f32 {
        crate::style::size(crate::style::Text::Title)
    }

    /// **The default.** Anything a player reads as language: an item's
    /// name, a row of a list, a sentence about a wound, the line saying
    /// what the pack weighs. If you are unsure which size something is,
    /// it is this one.
    pub fn body() -> f32 {
        crate::style::size(crate::style::Text::Body)
    }

    /// The small word naming a group of slots -- `WORN`, `WOUNDS`,
    /// `CRAFTING`, `STORED`. Smaller than body text on purpose: it is a
    /// label on a thing rather than something to read, and it is set in
    /// the quiet ink.
    ///
    /// 0.80 is the largest that still hangs inside the band the pack
    /// leaves over its trays.
    pub fn caption() -> f32 {
        crate::style::size(crate::style::Text::Caption)
    }

    /// A second line: a status, a unit, a reason, a tooltip, the
    /// `1-20 of 23` beside a caption. Always subordinate to something
    /// else on the same screen, and never the only thing said.
    pub fn note() -> f32 {
        crate::style::size(crate::style::Text::Note)
    }

    /// The number stamped in the corner of a slot.
    ///
    /// **Sized so three digits fit and are never shrunk.** It was 0.72
    /// with "if it does not fit, multiply by 0.8", which meant `128`
    /// was drawn visibly smaller than `12` in the square beside it --
    /// the single most visible case of the complaint this scale is the
    /// answer to. The largest stack in the game is 128 and a jug holds
    /// under a thousand units, so three digits is the whole of what has
    /// to fit; `a_three_digit_count_fits_a_slot_without_being_shrunk`
    /// is what holds this number down.
    pub fn count() -> f32 {
        crate::style::size(crate::style::Text::Count)
    }
}

/// How far the baseline sits below the `top` [`Painter::text`] is given.
///
/// What two labels of *different sizes on one row* have to agree on. A
/// glyph hangs from `top`, so sharing a `top` lines up the cap tops and
/// leaves the baselines a couple of pixels apart -- which is exactly
/// what a caption and the small count beside it looked like. Sharing a
/// baseline is what the eye reads as "one row".
pub const fn cap_height(scale: f32) -> f32 {
    PIXEL * scale * CAP_HEIGHT as f32
}

/// Where a caption over a row starts: its own height and a hair above the
/// row's top edge, because `Painter::text` hangs the glyphs down from `top`.
///
/// One answer for every stone screen. Each had its own -- four hundredths
/// and a bit on the pack, five on a chest -- so the same word sat at three
/// distances from the same kind of row.
pub fn caption_top_over(row_top: f32, scale: f32) -> f32 {
    row_top + cell_height(scale) + 0.006
}

/// An axis-aligned rectangle in UI coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    /// A rectangle of the given size centred on `(cx, cy)`.
    pub fn centred(cx: f32, cy: f32, width: f32, height: f32) -> Self {
        Self::new(
            cx - width / 2.0,
            cy - height / 2.0,
            cx + width / 2.0,
            cy + height / 2.0,
        )
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }

    pub fn centre_x(&self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }

    pub fn centre_y(&self) -> f32 {
        (self.y0 + self.y1) / 2.0
    }

    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }

    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }
}

/// Turns a physical cursor position into UI coordinates.
///
/// This has to be the exact inverse of the vertex shader's aspect divide.
/// When it isn't, the mouse works at one window size and is subtly offset
/// at every other -- which is a miserable thing to debug, so it lives
/// here next to the coordinate documentation and is covered by a test.
/// **The exact inverse of what the shader does**, and it has to be: the
/// vertex shader multiplies every interface position by the scale, so a
/// button that was authored at 0.4 is drawn at 0.8, and a click has to
/// be divided by the same number to land back on the button rather than
/// half a screen away from it. Two numbers that must agree, named in
/// both places -- see `hotbar.wgsl`.
pub fn cursor_to_ui(cursor: (f64, f64), size: (u32, u32), ui_scale: f32) -> (f32, f32) {
    let width = size.0.max(1) as f32;
    let height = size.1.max(1) as f32;
    let aspect = width / height;
    let scale = if ui_scale.is_finite() && ui_scale > 0.0 {
        ui_scale
    } else {
        1.0
    };
    let ndc_x = (cursor.0 as f32 / width) * 2.0 - 1.0;
    let ndc_y = 1.0 - (cursor.1 as f32 / height) * 2.0;
    (ndc_x * aspect / scale, ndc_y / scale)
}

/// Back the other way: from the space the interface is authored in to
/// the pixel the pointer would be at.
///
/// **The exact inverse of [`cursor_to_ui`]**, and there is a test that
/// round-trips the pair. It exists for the one screen that has to work
/// in both: the thumb-control arrangement editor draws controls whose
/// size and position are decided in *pixels* -- a finger is a physical
/// thing -- while everything it draws them with, and the cursor it
/// drags them by, is in interface space. A conversion that is only
/// nearly right there is a button that creeps away from the finger.
pub fn ui_to_cursor(at: (f32, f32), size: (u32, u32), ui_scale: f32) -> (f32, f32) {
    let width = size.0.max(1) as f32;
    let height = size.1.max(1) as f32;
    let aspect = width / height;
    let scale = if ui_scale.is_finite() && ui_scale > 0.0 {
        ui_scale
    } else {
        1.0
    };
    let ndc_x = at.0 * scale / aspect;
    let ndc_y = at.1 * scale;
    (((ndc_x + 1.0) / 2.0) * width, ((1.0 - ndc_y) / 2.0) * height)
}

/// How much of the screen's shorter side one finger covers.
///
/// The same argument -- and very nearly the same number -- as the thumb
/// controls make in `platform::touch::Layout`: phones differ by a factor
/// of three in pixel density and by more than that in pixel count, so
/// the only measure of "a finger" that survives the trip from one device
/// to the next is a fraction of the side the hand is wrapped around.
/// Three quarters of a thumb button.
///
/// **This used to say "about nine millimetres", and it was five** -- 30 dp
/// on the phone it was cut for, measured once the platform could say what
/// a dp was. A share of a screen is not a size; where the glass has said
/// (`publish_display`), [`Layout::finger`] is floored at
/// [`MIN_TARGET_DP`], and a phone's screens are drawn at their physical
/// size ([`Layout::physical`]). This is what is left where it has not.
pub const FINGER: f32 = 0.075;

/// One finger, in the units a centred screen is *authored* in.
///
/// [`Layout::finger`] measures a finger against the window and is
/// therefore a number a layout function cannot have: `sort_button_rect`
/// is called with no window in hand, by drawing code and by hit-testing
/// code alike, and threading a `Layout` into every rectangle on every
/// screen to ask one question is how the two halves of an inverse pair
/// drift apart.
///
/// The arithmetic that makes an authored number safe is short. `finger()`
/// is `FINGER * min(2, 2*aspect)`, and the window is two units tall, so
/// on anything at least as wide as it is tall the floor is exactly
/// `FINGER * 2`. A screen is drawn at [`Layout::fit`], which is
/// `.max(1.0)` -- **it never shrinks a screen**, only grows one -- so a
/// widget authored this tall is drawn at least this tall whatever the
/// interface size is set to. That is the property the alternative did not
/// have: sizing the buttons for the phone-at-1.65 the bug was reported on
/// would have put them back under a finger the moment somebody dragged
/// the setting down.
pub const FINGER_SIDE: f32 = FINGER * 2.0;

/// How big to draw something meant to be pressed.
///
/// `desktop` is the size it has always been where a mouse points at it;
/// where a finger does, it is floored at [`FINGER_SIDE`]. One helper
/// rather than a pair of constants per screen, because the number that
/// matters is the same number everywhere -- and a screen that grew its
/// own touch size by hand is a screen that will be a hundredth out from
/// the next one.
pub fn tappable(desktop: f32) -> f32 {
    tappable_when(desktop, touch_layout())
}

/// Whether the layout should be drawn for a finger.
///
/// What the game published ([`publish_primary_hand`]) with one door left
/// open for the tests, and the door is the whole reason this function
/// exists. The game's answer is a fact about the build, read once for the
/// process -- which means a phone's layout could only be measured by
/// running a suite a second time under a second build, and a measurement
/// that expensive is one nobody takes. The screens that grew touch sizes
/// would have shipped with nothing checking them.
///
/// A thread-local rather than a global, because `cargo test` runs tests
/// on several threads at once and a global would have one test's pretend
/// phone answering another test's question.
pub fn touch_layout() -> bool {
    if let Some(pretend) = PRETEND_TOUCH.with(std::cell::Cell::get) {
        return pretend;
    }
    skin().primary_hand.is_finger()
}

// Read by the game, set only by the tests (`pretend_touch`): in the game
// it is one thread-local read that answers `None`.
thread_local! {
    static PRETEND_TOUCH: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Makes this thread's layout functions answer for a finger (`Some(true)`),
/// a pointer (`Some(false)`) or the platform (`None`).
#[cfg(any(test, feature = "test-support"))]
pub fn pretend_touch(touch: Option<bool>) {
    PRETEND_TOUCH.with(|cell| cell.set(touch));
}

/// Runs `body` with every layout function answering as a phone's would.
///
/// Restored afterwards even if `body` panics, so a failing assertion
/// inside one of these cannot leave the rest of the thread's tests
/// measuring a phone they never asked for.
#[cfg(any(test, feature = "test-support"))]
pub fn as_a_phone<T>(body: impl FnOnce() -> T) -> T {
    struct Restore(Option<bool>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRETEND_TOUCH.with(|cell| cell.set(self.0));
        }
    }
    let _restore = Restore(PRETEND_TOUCH.with(std::cell::Cell::get));
    PRETEND_TOUCH.with(|cell| cell.set(Some(true)));
    body()
}

/// Runs `body` with the layout functions answering for the pointer named.
///
/// The general form of [`as_a_phone`]: a property that has to hold on a
/// desktop *and* on a phone is one loop over `[false, true]` rather than
/// the same assertions written twice.
#[cfg(any(test, feature = "test-support"))]
pub fn with_touch<T>(touch: bool, body: impl FnOnce() -> T) -> T {
    struct Restore(Option<bool>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PRETEND_TOUCH.with(|cell| cell.set(self.0));
        }
    }
    let _restore = Restore(PRETEND_TOUCH.with(std::cell::Cell::get));
    PRETEND_TOUCH.with(|cell| cell.set(Some(touch)));
    body()
}

/// The same, told what kind of pointer to answer for.
///
/// **The tests cannot use [`tappable`].** The game publishes its pointer
/// once for the process ([`publish_primary_hand`]); a property that could
/// only be checked by running the suite twice under two builds is a
/// property nobody would ever check. This is the form the assertions
/// call.
pub fn tappable_when(desktop: f32, touch: bool) -> f32 {
    if touch {
        desktop.max(FINGER_SIDE)
    } else {
        desktop
    }
}

/// Air between a screen that has grown and the edge of the window.
///
/// Physical rather than scaled: it is a margin, and a margin that grows
/// with the interface is a margin eating the room the interface wanted.
const SCREEN_MARGIN: f32 = 0.06;

/// How far past its authored size a fixed-shape screen grows on its own,
/// before the player has asked for anything.
///
/// **1.3, and it used to be 1.6 -- chosen per screen.** At 1.6 the pack
/// filled 1136x496 of a 1280x720 window, and every screen took that much
/// *of its own room*: the pack grew by 1.6, the chest ran out of height
/// at 1.34 and stopped, the anvil's list grew by 1.6 from a smaller
/// start. So the same square was 55 pixels in the pack and 44 in the
/// chest beside it, and on a phone the pack was drawn at 2.1 against the
/// chest's 1.34 -- the player's words were "the inventory looks strange,
/// it is huge relative to the other screens", and it was: its body text
/// was a size and a half of the settings screen's. Now every screen
/// grows by *one* number (the game's `screen_growth`), and this is how much of
/// it there is before the setting is touched: at 1.3 the pack comes to
/// about 920 pixels of a 1280 window, the chest's slots are the pack's
/// slots, and the writing is within a third of the menus' rather than
/// half again. The cap still matters most for the *small* screens: the
/// death notice and the anvil's job list have room to triple, and a
/// two-line notice drawn the height of a monitor is a billboard rather
/// than an interface. Everything here is capped again by the glass in
/// [`Layout::fit_wanted`], so this number can only ever make a screen
/// smaller than the window, never larger.
///
/// Rejected: growing to a fixed *fraction* of the window. That reads
/// well for the pack and badly for everything narrow -- a confirm
/// dialogue stretched to 80% of a 22:9 phone is a sentence with a metre
/// of air either side of it -- because the screens are not the same
/// shape and a fraction has no idea which one it is looking at.
const NATURAL_GROWTH: f32 = 1.3;

/// What this window is, and therefore how to lay a screen out on it.
///
/// ## The bug this replaced
///
/// There used to be one `fit_scale` for the whole interface, capping
/// every centred panel at what the *largest* of them could grow to. Its
/// height term was `1.0 / 0.95` -- a number with no screen in it -- so
/// on every device and every window shape the answer was 1.05. A player
/// dragging INTERFACE SIZE from 1.0 to 4.0 watched the reading climb and
/// the interface grow by five percent and stop. The setting was not
/// merely capped, it was inert.
///
/// Two things were wrong with it, and they need different answers:
///
/// * **One cap for every screen.** A confirm dialogue is half a screen
///   tall and could double; it was held to 1.05 because the settings
///   panel could not. So the cap is now per screen: [`fit`](Self::fit)
///   takes the half-extents of the thing being drawn.
/// * **A panel that can only be multiplied.** y is always -1..1, so a
///   panel already reaching 0.95 has five hundredths of a screen to grow
///   into, whatever anybody asks for. That one is not a cap to be
///   loosened -- it is arithmetic. The settings screen answers it by
///   scaling its *content* instead: [`at`](Self::at) makes the rows and
///   the buttons as big as was asked for, the panel stays the size the
///   screen allows, and fewer rows are visible. That is a layout, and it
///   cannot overflow however far the setting is pushed.
///
/// ## The desktop
///
/// At any window with the scale left at 1.0, `at(v) == v`,
/// `fit(_) == 1.0` and `finger() == 0.0` -- so a screen rewritten in
/// terms of a layout draws exactly the geometry it drew before. There is
/// a test that says so, and it is the one that matters: the desktop was
/// not what was broken.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    /// Half the window's width in UI units: x runs -aspect..aspect.
    aspect: f32,
    /// What the player asked for -- on a phone, already multiplied onto
    /// the glass's physical size ([`Layout::physical`]).
    requested: f32,
    /// The setting itself, before a phone's physical size was laid under
    /// it: what [`with_touch`](Self::with_touch) works from, so that
    /// asking twice cannot multiply twice.
    asked: f32,
    /// Whether a finger, rather than a pointer, is what aims at this.
    touch: bool,
    /// How many dp one interface unit is on this window, where the
    /// platform said ([`publish_display`]). See [`Layout::physical`].
    unit_dp: Option<f32>,
}

impl Layout {
    /// The layout for a window of this shape at this interface size, for
    /// whatever the game said points at it ([`skin`]).
    pub fn for_screen(aspect: f32, requested: f32) -> Self {
        Self::for_skin(aspect, requested, skin())
    }

    /// The same, for a skin in hand rather than the one published: what
    /// `for_screen` asks, with the game's answer.
    pub fn for_skin(aspect: f32, requested: f32, skin: Skin) -> Self {
        let asked = if requested.is_finite() && requested > 0.0 {
            requested.clamp(SMALLEST_SIZE, 4.0)
        } else {
            1.0
        };
        Self {
            aspect: if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 },
            requested: asked,
            asked,
            touch: false,
            unit_dp: published_unit_dp(),
        }
        .with_touch(skin.primary_hand.is_finger())
    }

    /// A phone's layout for a window of `unit_dp` dp an interface unit,
    /// whatever was published: what a test of one particular phone asks.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_phone(aspect: f32, requested: f32, unit_dp: f32) -> Self {
        Self { unit_dp: Some(unit_dp), ..Self::for_screen(aspect, requested) }.with_touch(true)
    }

    /// The same layout, for a finger or a pointer whatever the platform
    /// says -- what `for_screen` itself asks, with the platform's answer.
    ///
    /// **Never smaller than authored, under a finger.** Every screen is
    /// authored with its buttons a finger tall (`tappable`), and an
    /// interface size under one shrank them below it: at 0.5 a phone's
    /// world form had steppers 0.08 across against the 0.15 a finger
    /// needs. A phone answers a size under one as one.
    ///
    /// **...and where the glass's density is known, never smaller than its
    /// physical size.** A phone's setting starts at [`PHONE_DEFAULT_SIZE`],
    /// and that default now *means* the physical size ([`physical`]): the
    /// setting multiplies on top of it, each step above the default a step
    /// bigger, and a step below it answered as the default -- under the
    /// physical size the writing is under its floor and the squares under
    /// a finger, which is what "never smaller than authored" was for.
    ///
    /// **...and then a step below it was made to mean something**
    /// ([`phone_share`]): the bottom third of the setting was inert on a
    /// phone, and a player who found the interface too big pushed it to
    /// 0.5 and saw nothing move. Under the default it now walks down to
    /// [`PHONE_SMALLEST`] of the physical size, which is as far as the
    /// writing goes before it is under [`MIN_CAP_DP`]; the targets a finger
    /// presses keep their dp floors on their own ([`Layout::finger`]), so
    /// "never under a finger" still holds where it was ever true.
    ///
    /// Rejected: a phone's default going to 1.0, with the setting a plain
    /// multiplier on the physical size. Every phone that has ever saved its
    /// settings saved 1.5, and it would open the next build at half again
    /// the physical size -- 2.7 on the owner's phone -- with every screen
    /// against the glass and the menus down to three rows. A migration
    /// could catch the saved 1.5, and could not tell it from a player who
    /// chose 1.5 on purpose.
    ///
    /// [`physical`]: Self::physical
    pub fn with_touch(self, touch: bool) -> Self {
        let probe = Self { touch, ..self };
        let requested = if !touch {
            self.asked
        } else if probe.unit_dp.is_some() {
            probe.physical() * phone_share(self.asked)
        } else {
            self.asked.max(1.0)
        };
        Self { touch, requested, ..self }
    }

    /// How many dp one interface unit is on this window, where the
    /// platform said.
    pub fn unit_dp(&self) -> Option<f32> {
        self.unit_dp
    }

    /// `units` of interface space in dp on this window, where the platform
    /// said what a dp is.
    pub fn dp(&self, units: f32) -> Option<f32> {
        self.unit_dp.map(|unit| units * unit)
    }

    /// The smallest size of writing (a [`size`] scale, drawn straight onto
    /// the window, not grown afterwards) whose capitals reach
    /// [`MIN_CAP_DP`] on this glass -- or zero where the glass has not said
    /// what a dp is, or a mouse is the pointer.
    ///
    /// For the few lines a screen writes at a fixed size rather than at
    /// [`at`](Self::at): a version number, a key squeezed into what room
    /// is left. A line that cannot have this much is left off a phone
    /// rather than drawn at a size it cannot be read at.
    pub fn smallest_writing(&self) -> f32 {
        match (self.touch, self.unit_dp) {
            (true, Some(unit)) if unit > 0.0 => MIN_CAP_DP / (cap_height(1.0) * unit),
            _ => 0.0,
        }
    }

    /// How much a screen authored in interface units has to grow on this
    /// glass to be the physical size it was authored at: one on a
    /// desktop, and on a phone whatever puts [`AUTHORED_UNIT_DP`] dp
    /// under every unit.
    ///
    /// **The size the interface was authored at, in dp, is the size a
    /// phone draws it at.** Every screen was cut on a 720-line desktop
    /// window with the scale left at one -- 360 pixels a unit, and a
    /// desktop pixel is a dp -- and at that size its squares are 45 dp,
    /// its tappable rows 54 dp and its smallest writing (a slot's count,
    /// [`size::count`]) a cap height of 8.6 dp. Those are the numbers a
    /// phone is held to ([`MIN_TARGET_DP`], [`MIN_CAP_DP`]), so the one
    /// factor that keeps all of them is the one that restores the
    /// authored dp: 360 over what a unit is here. On the owner's phone,
    /// 1220 pixels tall at three pixels a dp, a unit is 203 dp and this
    /// is 1.77; on a 720-pixel phone at two pixels a dp, 2.0.
    ///
    /// **What it replaced** was a fraction of the screen: a finger was
    /// 0.075 of the short side and a phone's setting started at 1.5, and
    /// neither knew what a millimetre was. The pack's squares came out
    /// 42 dp on the phone this was cut for and 37 on a smaller one, the
    /// gauges' strips 4 dp and the recipe book's writing a cap of six --
    /// "you have to squint", in the owner's words.
    ///
    /// One where the density is unknown: a desktop, and every test that
    /// did not ask for a phone.
    pub fn physical(&self) -> f32 {
        match (self.touch, self.unit_dp) {
            (true, Some(unit)) if unit.is_finite() && unit > 0.0 => (AUTHORED_UNIT_DP / unit).max(1.0),
            _ => 1.0,
        }
    }

    /// A desktop window with the scale left alone: the layout every
    /// helper here is the identity on.
    /// The same screen, held by a hand: the finger floor and the keyboard
    /// on. `for_screen` asks the platform, which in a test is a desktop
    /// whatever `as_a_phone` says, so a test of a phone layout asks here.
    #[cfg(any(test, feature = "test-support"))]
    pub fn touch_for_screen(aspect: f32, requested: f32) -> Self {
        Self { touch: true, ..Self::for_screen(aspect, requested) }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn desktop() -> Self {
        Self::for_screen(16.0 / 9.0, 1.0)
    }

    /// Half the window's width in interface units: x runs from minus
    /// this to this.
    pub fn aspect(&self) -> f32 {
        self.aspect
    }

    /// A length the player asked to be bigger: a row, a button, a slot,
    /// a size of writing.
    ///
    /// Anything *not* passed through this is a decision that it should
    /// stay the size it is on a desktop -- a title, a help line, the air
    /// between a panel and the window edge. On a screen with no vertical
    /// room a title scaled half again costs two rows of the thing the
    /// player actually came for.
    pub fn at(&self, desktop: f32) -> f32 {
        desktop * self.requested
    }

    /// How much bigger than the desktop the writing on this screen is.
    ///
    /// What a [`Painter`] is handed so a button drawn twice the height
    /// letters itself twice the size. See `Painter::content`.
    pub fn content(&self) -> f32 {
        self.requested
    }

    /// How wide to draw a centred panel that is `desktop` wide on a
    /// desktop.
    ///
    /// It grows with the interface size and stops at the window, which
    /// is the fix for the settings panel being **a fixed box in the
    /// middle of a window twice as wide as it**: on a 22:9 phone its
    /// rows were squeezed into 2.3 units of a 4.4-unit screen, with the
    /// label, the reading and the buttons fighting over the last
    /// quarter of them.
    ///
    /// It narrows as well as widens -- on a square window the settings
    /// panel was 1.15 wide against a screen 1.0 wide, and the last
    /// column of buttons was simply off the glass. A narrower row is a
    /// row with less space in it, which the labels handle by fitting
    /// themselves; a row past the edge is a row with buttons that
    /// cannot be pressed.
    pub fn panel_half_width(&self, desktop: f32) -> f32 {
        let room = (self.aspect - SCREEN_MARGIN).max(0.2);
        self.at(desktop).min(room)
    }

    /// A layout for a screen whose vertical room is already spoken for.
    ///
    /// **The direction a phone has nothing to spare in.** y is always
    /// -1..1 whatever the window, so a screen that already piles up 1.3
    /// units of furniture at a desktop's size can grow that pile by half
    /// again only by putting a third of it off the glass. `room` is the
    /// band the pile has to fit in and `stack` is what it comes to at a
    /// desktop's size; the answer is a layout whose `at` grows content
    /// by what is left and no further.
    ///
    /// **Width is deliberately not capped by it.** Width is the one
    /// thing a 22:9 screen has going spare, so a screen asks *this* for
    /// its heights and the original for `panel_half_width` -- a create-
    /// world form on a phone wants long fields much more than it wants
    /// tall ones, and the two answers are different numbers.
    ///
    /// **Squeezed below the authored size when the room is short**, which
    /// [`within`](Self::within) refuses to do: a menu screen's body is
    /// what is left between a title and an action bar that are both fixed
    /// (`menu::Frame`), and content that does not fit it overlaps one of
    /// them. Down to half, where writing stops being legible; anything
    /// pressed keeps its finger floor, which is not scaled by this.
    pub fn squeezed(&self, room: f32, stack: f32) -> Layout {
        Layout { requested: self.requested.min(room.max(0.001) / stack.max(0.001)).max(0.5), ..*self }
    }

    /// [`squeezed`](Self::squeezed), floored at the authored size: what a
    /// screen laid out by hand asks.
    pub fn within(&self, room: f32, stack: f32) -> Layout {
        Layout {
            requested: self
                .requested
                .min(room.max(0.001) / stack.max(0.001))
                .max(1.0),
            ..*self
        }
    }

    /// The largest a screen with these half-extents may be drawn at.
    ///
    /// For the screens that are a fixed shape and simply want to be
    /// bigger -- the pack, a chest, the death notice. `extent` is what
    /// the screen occupies about the point it grows from, so the answer
    /// is what fits, and never less than 1.0: a screen too big for the
    /// window at its authored size is clipped either way, and shrinking
    /// it would make it unreadable as well as cut off.
    ///
    /// **The authored size is a floor, not a target** -- rule 1 at the
    /// top of this file, and the reason it is rule 1. This used to
    /// answer `requested`, which is 1.0 until a player goes looking for
    /// INTERFACE SIZE, so the default was *never grow*: at 1280x720 the
    /// pack came out 710x310 pixels in the middle of an empty window and
    /// the anvil's job list 445x380. The room was there the whole time
    /// and nothing asked for it.
    ///
    /// So the room is taken first -- [`NATURAL_GROWTH`] of it, or as
    /// much as there is -- and what the player asked for multiplies
    /// *that*. The setting therefore still moves the interface at every
    /// step (`the_interface_size_setting_actually_changes_the_interface`
    /// is unchanged) and still cannot push a screen off the glass,
    /// because both halves go through [`fit_wanted`](Self::fit_wanted).
    pub fn fit(&self, extent: (f32, f32)) -> f32 {
        let natural = self.fit_wanted(NATURAL_GROWTH, extent);
        self.fit_wanted(self.requested * natural, extent)
    }

    /// `growth`, or less if a screen of this extent would leave the glass
    /// at it -- and never under 1.0.
    ///
    /// What a screen grown by a shared growth (a game's `screen_growth`) asks about its *own*
    /// shape: the shared number is what fits the pack and a chest, and a
    /// screen taller than both has to stop where its own room runs out.
    pub fn no_more_than(&self, growth: f32, extent: (f32, f32)) -> f32 {
        self.fit_wanted(growth, extent)
    }

    /// The largest a screen with these half-extents can ever be drawn at
    /// on this window, whatever anybody asks for: the glass, less the
    /// margin every screen keeps.
    ///
    /// **What the interface-size setting runs into, and the reason it
    /// has to be askable.** Now that a screen takes the room before the
    /// setting is consulted, a big screen on a small window is already
    /// against this when the player first opens it, and no further
    /// setting can move it. The tests that check the setting still does
    /// something therefore have to be able to tell "this step did
    /// nothing" from "this step did nothing *because there is no room
    /// left*", and those are different bugs.
    ///
    /// `cfg(test)` for the reason [`desktop`](Self::desktop) is: nothing
    /// the game draws needs to ask this, because [`fit`](Self::fit)
    /// already applies it. Left in the build it is one dead-code warning
    /// in a repository whose standard is that there are none.
    #[cfg(any(test, feature = "test-support"))]
    pub fn ceiling(&self, extent: (f32, f32)) -> f32 {
        self.fit_wanted(f32::INFINITY, extent)
    }

    /// As big as asked, capped by the glass.
    /// `wanted`, or as much less as a screen of this extent needs to stay
    /// on the glass -- **with no floor under it.**
    ///
    /// For the one screen that may be drawn under its authored size: the
    /// pack, on a window too narrow for it and its rail (see
    /// `inventory_screen::grow_by` for why that is the pack alone, and
    /// why never on a touch screen). The margin every screen keeps is
    /// kept while that costs nothing under 1.0 -- exactly the room
    /// [`fit`](Self::fit) would have left -- and given up before the pack
    /// is: a screen at its authored size is allowed into the margin by
    /// `fit`'s own floor, and a pack shrunk further than the glass needs
    /// would be smaller than the rule it is keeping.
    pub fn shrink_to_fit(&self, wanted: f32, extent: (f32, f32)) -> f32 {
        let (across, down) = (extent.0.max(0.001), extent.1.max(0.001));
        let kept = wanted
            .min((self.aspect - SCREEN_MARGIN).max(0.001) / across)
            .min((1.0 - SCREEN_MARGIN).max(0.001) / down);
        if kept >= 1.0 {
            return kept;
        }
        let glass = wanted.min(self.aspect / across).min(1.0 / down);
        kept.max(glass.min(1.0))
    }

    fn fit_wanted(&self, wanted: f32, extent: (f32, f32)) -> f32 {
        let room_x = (self.aspect - SCREEN_MARGIN).max(0.001);
        let room_y = (1.0 - SCREEN_MARGIN).max(0.001);
        wanted
            .min(room_x / extent.0.max(0.001))
            .min(room_y / extent.1.max(0.001))
            .max(1.0)
    }

    /// The largest a screen pinned to a *corner* may be drawn at.
    ///
    /// The same question as [`fit`](Self::fit) with twice the room in
    /// each direction: something growing from the middle runs out of
    /// screen at half the window, and something growing from a corner
    /// has the whole of it.
    ///
    /// **Without the natural growth [`fit`](Self::fit) now applies**, and
    /// the difference is what a corner screen *is*. The only one is the
    /// chat log, which is drawn over a world the player is still looking
    /// at: it is a thing that appears beside the game rather than in
    /// place of it, and a log that helped itself to a third of the glass
    /// the moment somebody said hello would be covering the thing the
    /// message is about. A screen that replaces the world should take
    /// the room; one that sits beside it should take what it was asked
    /// for and no more.
    pub fn fit_from_corner(&self, extent: (f32, f32)) -> f32 {
        self.fit_wanted(self.requested, (extent.0 / 2.0, extent.1 / 2.0))
    }

    /// Where a click landed, in the space a screen of this extent was
    /// authored in.
    ///
    /// **The exact inverse of [`scale_about`]**, and it has to be: the
    /// frame loop multiplies a screen's geometry by `scale` and a click
    /// divided by anything else lands where the button is not. It takes
    /// the factor rather than working it out again from an extent,
    /// because there are two ways to arrive at one -- see
    /// [`fit_touchable`](Self::fit_touchable) -- and re-deriving it here
    /// is how the two answers drift apart. Covered by a test.
    pub fn hit(&self, at: (f32, f32), scale: f32) -> (f32, f32) {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        (at.0 / scale, at.1 / scale)
    }

    /// The smallest a thing worth tapping may be, or zero where the
    /// pointer is a mouse.
    ///
    /// Zero rather than some small number, so that on a desktop this
    /// term drops out of the `max` arithmetic it appears in and cannot
    /// move a pixel of a layout it was never meant to touch.
    ///
    /// **A floor under a widget, never under a whole screen.** The
    /// difference is what makes it safe. A settings row that is a finger
    /// tall costs nothing but a row of the list, so the floor buys
    /// usable buttons for free -- they were forty-nine pixels. A *pack*
    /// floored the same way would have to grow bodily, and the arithmetic
    /// on the screen this was cut for made it grow past everything the
    /// player could ask for below 1.5: the setting moved and the pack
    /// sat still, which is the disease this whole pass was for. Three
    /// pixels of slot are not worth half the range of a setting.
    pub fn finger(&self) -> f32 {
        if !self.touch {
            return 0.0;
        }
        // The shorter side, because that is the one the hand is wrapped
        // around -- see `FINGER`. In UI units the window is 2 tall and
        // 2*aspect wide.
        let share = FINGER * 2.0f32.min(2.0 * self.aspect);
        // ...and never under `MIN_TARGET_DP` where the glass says what a
        // dp is. The share alone was 30 dp on the phone it was cut for: a
        // fraction of a screen is not a size, and a menu row one finger
        // tall by it was under every platform's floor.
        match self.unit_dp {
            Some(unit) if unit.is_finite() && unit > 0.0 => share.max(MIN_TARGET_DP / unit),
            _ => share,
        }
    }

    /// How far from the middle a screen may reach sideways.
    ///
    /// The right-hand edge, less the margin every screen keeps. What
    /// anything laid out about the centre has to check itself against
    /// -- a pair of buttons at the top of the interface-size range is
    /// wider than a 4:3 window.
    pub fn edge(&self) -> f32 {
        (self.aspect - SCREEN_MARGIN).max(0.1)
    }

    /// How far up the glass the on-screen keyboard reaches, or `None`
    /// where there isn't one.
    ///
    /// See [`KEYBOARD_TOP`] for the number and why it is a guess.
    pub fn keyboard_top(&self) -> Option<f32> {
        self.touch.then_some(KEYBOARD_TOP)
    }

    /// Whether this screen is aimed at with a finger.
    pub fn is_touch(&self) -> bool {
        self.touch
    }
}

/// How far up the glass an on-screen keyboard reaches.
///
/// **A guess, and it has to be one.** Android does not tell the
/// interface how tall its keyboard is: `android-activity` 0.5 reports
/// only that the insets *changed*, not what they became, and the
/// manifest's `adjustResize` -- which would have shrunk the surface and
/// made the question moot -- is ignored outright for a fullscreen
/// window, which this game's is.
///
/// So nothing tries to dodge the keyboard by however much. Everything
/// worth typing into is laid out above this line, which is correct
/// whether the keyboard covers the window or shrinks it. The number is
/// what "down here" means: a stock keyboard on a phone held sideways
/// comes to a little under half the glass.
///
/// **Anything that draws a field must check itself against this**, and
/// there are tests that say so. The chat box did not, for a while: it
/// was pinned to the bottom-left corner like the log it belongs to, and
/// on a phone that put the line being typed, the caret, and both of its
/// buttons underneath the keyboard that was typing into it.
pub const KEYBOARD_TOP: f32 = -0.10;

/// Grows a run of finished interface geometry around a fixed point.
///
/// The free form of [`Painter::scale_about`], for the frame loop, which
/// appends every piece of the interface into one list and has no
/// painter in hand between them. See that method for why the origin
/// matters more than the factor.
pub fn scale_about(vertices: &mut [UiVertex], origin: (f32, f32), scale: f32) {
    if !scale.is_finite() || (scale - 1.0).abs() < 1e-4 {
        return;
    }
    for vertex in vertices {
        vertex.position[0] = origin.0 + (vertex.position[0] - origin.0) * scale;
        vertex.position[1] = origin.1 + (vertex.position[1] - origin.1) * scale;
    }
}

/// How far apart two colours are, as the ratio a person reading has to
/// live with.
///
/// The WCAG contrast ratio: 1 is two identical colours, 21 is black on
/// white. **Computed on the numbers as written**, which is correct here
/// and would be wrong almost anywhere else: the interface is drawn into
/// an sRGB surface, so what the shader is handed is already linear
/// light, and relative luminance of a grey in linear light is the grey
/// itself. Colours are weighted the way the standard weights them --
/// green carries most of the brightness a human eye reports, blue
/// almost none.
///
/// This exists because "does this read" had been a matter of opinion,
/// and opinions were being formed on a bright desk. See
/// `small_text_is_readable_against_everything_it_is_drawn_on`.
///
/// Only the tests measure; nothing in the game asks at run time, so it
/// is not compiled into the game. It stays here rather than in the test
/// module because it belongs beside the palette it judges -- somebody
/// adding a colour should meet this function on the way past.
#[cfg(any(test, feature = "test-support"))]
pub fn contrast(a: [f32; 4], b: [f32; 4]) -> f32 {
    let luminance = |c: [f32; 4]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let (x, y) = (luminance(a), luminance(b));
    let (hi, lo) = if x > y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

/// `top` painted over `bottom`, the way the blender does it.
///
/// [`contrast`] answers what a person sees, and what a person sees is
/// never the colour a constant holds: every control over the world is
/// translucent, so the colour that reaches the eye is a mixture with
/// whatever is behind it. Measuring the constants alone says a thumb
/// button's letters are near-white on near-black -- a fine reading of
/// two numbers that are never both on screen.
///
/// The result is opaque: it is a colour that has already been shown,
/// not one still waiting to be mixed.
///
/// See `a_thumb_button_can_be_read_against_the_world_behind_it`.
#[cfg(any(test, feature = "test-support"))]
pub fn over(top: [f32; 4], bottom: [f32; 4]) -> [f32; 4] {
    let a = top[3];
    [
        top[0] * a + bottom[0] * (1.0 - a),
        top[1] * a + bottom[1] * (1.0 - a),
        top[2] * a + bottom[2] * (1.0 - a),
        1.0,
    ]
}

/// The largest text scale at which `text` fits inside `rect`.
///
/// Written because a label on a thumb button is not a label of a known
/// length any more: a button carries a key, and the key's name is `G`
/// or `SPACE` or `L SHIFT`. Sized by a constant, the short ones look
/// right and the long ones run out over the world; sized by dividing a
/// constant by the letter count, the long ones fit and the short ones
/// shrink for no reason.
///
/// So: as big as it can be, bounded by both sides of the box. `fill` is
/// how much of the box the writing is allowed to take -- never all of
/// it, or the letters touch the border and the button stops reading as
/// a button.
pub fn scale_to_fit(rect: Rect, text: &str, fill: f32) -> f32 {
    let letters = text_width(text).max(1) as f32;
    let by_width = rect.width().abs() * fill / (PIXEL * letters);
    let by_height = rect.height().abs() * fill / (PIXEL * GLYPH_HEIGHT as f32);
    by_width.min(by_height).max(0.0)
}

/// Moves a run of finished interface geometry across and up the glass.
///
/// **The one thing `scale_about` cannot express.** Growing a widget
/// about the corner it is pinned to keeps it in that corner, which is
/// the whole point -- and it is exactly wrong for a widget that has to
/// clear something the corner does not know about. The chat box is
/// pinned bottom-left and has to stand above the on-screen keyboard;
/// under a scale of less than one, a box authored above
/// [`KEYBOARD_TOP`] is pulled back down under it, because everything is
/// pulled back toward the corner.
///
/// So the lift is applied to the grown geometry, after the growth, and
/// whatever inverts the growth has to subtract it first. See
/// `chat::keyboard_lift`, which both sides call so there is only one
/// number.
pub fn shift(vertices: &mut [UiVertex], (dx, dy): (f32, f32)) {
    if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
        return;
    }
    for v in vertices {
        v.position[0] += dx;
        v.position[1] += dy;
    }
}

/// [`shift`] straight up: what the chat's keyboard clearance was before
/// the chat learnt to step sideways past the thumbs. Kept for the tests
/// that lift a picture of the chat the way the frame once did.
#[cfg(any(test, feature = "test-support"))]
pub fn lift(vertices: &mut [UiVertex], dy: f32) {
    if !dy.is_finite() || dy == 0.0 {
        return;
    }
    for v in vertices {
        v.position[1] += dy;
    }
}

/// Where a point on the glass was before [`scale_about`] moved the
/// interface out from under it.
///
/// **The exact inverse of `scale_about`**, and the thing a tap on the
/// HUD has to go through. The hotbar is authored at a fixed size and
/// then grown about the bottom of the screen; a finger lands in the
/// *grown* picture, and asking `hotbar::slot_at` about that point
/// straight away asks it about the layout as it would have been at
/// scale one. At an interface size of two, that is a bar half as wide
/// as the one being tapped, and every slot but the middle answers
/// wrongly.
///
/// There is a test that composes the two and gets the identity back.
pub fn unscale_about(point: (f32, f32), origin: (f32, f32), scale: f32) -> (f32, f32) {
    if !scale.is_finite() || scale <= 0.0 {
        return point;
    }
    (
        origin.0 + (point.0 - origin.0) / scale,
        origin.1 + (point.1 - origin.1) / scale,
    )
}

/// Where a piece of the interface is pinned, and therefore the point it
/// grows around.
///
/// Named rather than passed as a bare pair, because every one of these
/// is a decision about what stays put when the interface gets bigger,
/// and a wrong pair is a piece of the interface that walks off the
/// screen. `aspect` is the half-width of the interface space -- the
/// screen's right edge.
pub mod anchor {
    /// The bottom of the screen: the hotbar and everything hanging off
    /// it. Grows upward.
    pub const BOTTOM: fn(f32) -> (f32, f32) = |_aspect| (0.0, -1.0);
    /// The middle: every screen a player opens. Grows outward, which is
    /// what a dialogue should do.
    pub const CENTRE: fn(f32) -> (f32, f32) = |_aspect| (0.0, 0.0);
    /// The bottom-left corner: the chat log, which fills upward from
    /// where the box is typed.
    pub const BOTTOM_LEFT: fn(f32) -> (f32, f32) = |aspect| (-aspect, -1.0);
    /// The top of the screen: the sail's dial, which hangs from it and
    /// grows downward. Anything pinned to an edge has to grow *away* from
    /// that edge, or making the interface larger pushes it off the screen.
    pub const TOP: fn(f32) -> (f32, f32) = |_aspect| (0.0, 1.0);
}

/// Whether a pressable thing is being pointed at or pressed.
///
/// Three states and not two, because a phone has no pointer: a thumb
/// button is never hovered and always either idle or held, and a
/// desktop button is never held long enough to matter but is hovered
/// constantly. One enum covers both, so a screen does not have to know
/// which kind of glass it is on to draw a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Idle,
    Hovered,
    Held,
}

/// How big a settings row's furniture is.
///
/// **Passed rather than worked out from the row's own height**, which is
/// what it was. A row used to letter itself in proportion to how tall it
/// was, on the reasoning that a screen with enough settings on it to
/// squeeze the rows should not have labels standing taller than the bars
/// they sit in. That reasoning is sound downward and wrong upward: on a
/// phone a row is as tall as the *finger* that has to hit it, which is
/// nearly twice the height the writing wants, and deriving one from the
/// other made a touch-sized row shout.
///
/// So the two are separate now. The row is as tall as the finger; the
/// writing on it is as big as the player asked for.
#[derive(Debug, Clone, Copy)]
pub struct RowStyle {
    /// How big the label is written.
    pub text: f32,
    /// How big the reading is, against the label.
    ///
    /// One caller uses anything but 1.0: a switch, whose reading is a
    /// word (`ON`/`OFF`, and in Russian `ВКЛ`/`ВЫКЛ`) rather than a
    /// number with a unit after it. A word set at the label's size reads
    /// as a second label competing with the first, and the Russian one
    /// is wide enough to crowd the button beside it; a number never is.
    pub value: f32,
    /// How much of the row, measured from its right edge, the buttons
    /// own -- and therefore what everything else on the row has to keep
    /// clear of.
    ///
    /// It was a constant in this module and a second constant in the
    /// settings screen, four hundred lines apart, and the reading was
    /// right-aligned against the wrong one of them. Now there is one
    /// number and the screen that draws the buttons is the one that says
    /// how wide they are -- which it has to be, because on a phone they
    /// are as wide as a finger and on a desktop they are not.
    pub controls: f32,
}

/// Collects UI geometry.
pub struct Painter {
    pub vertices: Vec<UiVertex>,
    font: FontAtlas,
    /// Which skin the shared widgets draw in. See `Theme`.
    theme: Theme,
    /// Which pictures the panels, cells and boards are drawn out of.
    ///
    /// Taken once, when the painter is made, rather than looked up per
    /// quad: it is an atomic read, and a screen draws a few thousand
    /// quads.
    skin: Skin,
    /// How big the writing on a full-size widget is, against the
    /// desktop's one.
    ///
    /// **Only ever a ceiling.** `button` and `field` letter themselves
    /// in proportion to their own height so a short widget does not
    /// shout, and that proportion was capped at 1.0 -- the size the
    /// design was drawn at. On a phone every button is half again
    /// taller and every one of them was still lettered for a desktop,
    /// which is a bigger button with the same small word on it. This
    /// raises the ceiling and nothing else: at 1.0 the arithmetic is
    /// what it always was. See `Layout::content`.
    content: f32,
    /// The window's pixels, when the caller knows them. See [`Screen`];
    /// `None` draws exactly what was drawn before it existed.
    screen: Option<Screen>,
}

/// The window this interface lands on, in its own pixels.
///
/// **Text that fits on a small window was text nobody could read on it.**
/// The interface is laid out in a space one unit to half the window's
/// height, so its letters are a fixed share of the window -- and a font
/// pixel (`PIXEL`) is 0.0031 of a unit. On a 640 by 360 window that is 0.56
/// of a screen pixel at the body size and 0.45 at the first minute's line:
/// a nine-column typewriter letter in four pixels. The four reads a pixel
/// in `hotbar.wgsl` keep a stroke from vanishing, but nothing can keep the
/// bar of an `e` apart from its bowl in four pixels -- "there are stones"
/// came out `thsrs ars stonss` and "ground" `grcund` (the night check,
/// `05_hint_text_640x360_zoom.png`).
///
/// So text that has room to grow is never drawn under one screen pixel a
/// font pixel ([`legible`](Self::legible)), and text drawn at exactly whole
/// screen pixels is laid on the pixel grid (`Painter::text`): at 1:1 the
/// face is the picture it was drawn as, and half a pixel off the grid every
/// one-pixel stroke is two grey ones.
///
/// Rejected: **a whole number of screen pixels a font pixel at every size.**
/// It is the crispest, and it moves every line in the game up or down by as
/// much as a quarter on a big window, where the four reads already draw the
/// face evenly -- every label fitted to its button would be refitted for a
/// gain nobody asked for. Rejected too: **flooring all text, everywhere.**
/// A panel's rows are authored in units, not pixels, and a label grown past
/// its row on a small window is a label written over the next one; the
/// floor is for text that stands alone over the world with nothing beside
/// it to run into, and a caller asks for it by name.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// The window's height in pixels: the interface's two units of height.
    pub height: f32,
    /// Width over height: x runs `-aspect..aspect`.
    pub aspect: f32,
    /// How much what is painted is multiplied by afterwards (`scale_about`,
    /// the HUD's growth with INTERFACE SIZE). A font pixel is judged by the
    /// size it reaches the screen at, not the size it was painted.
    pub growth: f32,
}

impl Screen {
    pub fn new(width: u32, height: u32) -> Self {
        let height = height.max(1) as f32;
        Self { height, aspect: width.max(1) as f32 / height, growth: 1.0 }
    }

    /// The same window, for a painting that will be grown by `growth`
    /// about some anchor once it is done.
    pub fn grown_by(self, growth: f32) -> Self {
        Self { growth: if growth.is_finite() && growth > 0.0 { growth } else { 1.0 }, ..self }
    }

    /// One screen pixel, in the painting's units: what will be one pixel
    /// once the painting has been grown.
    pub fn pixel(&self) -> f32 {
        2.0 / (self.height * self.growth)
    }

    /// Whether the painting reaches the screen at the size it is painted,
    /// so a place on its pixel grid is a place on the window's.
    pub fn ungrown(&self) -> bool {
        (self.growth - 1.0).abs() < 1e-4
    }

    /// How many screen pixels a font pixel is at `scale`.
    pub fn font_pixel(&self, scale: f32) -> f32 {
        PIXEL * scale / self.pixel()
    }

    /// `scale`, or -- where a font pixel would be under one screen pixel --
    /// the scale at which it is exactly one.
    pub fn legible(&self, scale: f32) -> f32 {
        if self.font_pixel(scale) >= 1.0 {
            scale
        } else {
            self.pixel() / PIXEL
        }
    }

    /// `x` moved onto the nearest boundary between two columns of pixels.
    pub fn snap_x(&self, x: f32) -> f32 {
        let px = self.pixel();
        ((x + self.aspect) / px).round() * px - self.aspect
    }

    /// `y` moved onto the nearest boundary between two rows of pixels.
    pub fn snap_y(&self, y: f32) -> f32 {
        let px = self.pixel();
        1.0 - ((1.0 - y) / px).round() * px
    }
}

/// One line of text a painter drew, with the box it occupies.
///
/// **Test-only, and it exists because the overlaps were found by a
/// person looking at PNGs.** A caption written across the slots it
/// names, or a count and a heading sharing a row, is invisible to every
/// test this interface had: the vertex list says a glyph is at a
/// coordinate, not which line it belongs to, and a test cannot tell a
/// caption's `C` from a count's `1`. Recording the *call* gives a test
/// the one thing it needs, which is a box round each line.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub rect: Rect,
    pub text: String,
    pub scale: f32,
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static WRITTEN: std::cell::RefCell<Option<Vec<Written>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `body` and answers every line of text drawn inside it.
///
/// **A recorder rather than a field on the painter**, because a screen
/// is not built through one painter that the caller keeps: `build_into`
/// takes a vertex list, makes a painter, and hands the list back. A
/// field would have needed every one of those signatures to grow a way
/// of getting it out again. A thread-local costs nothing in the game --
/// it is not compiled into it -- and works through any entry point.
///
/// A thread-local and not a global, for the reason `PRETEND_TOUCH` is
/// one: `cargo test` runs several tests at once and a global would have
/// one test recording another test's screen.
#[cfg(any(test, feature = "test-support"))]
pub fn while_recording_text<T>(body: impl FnOnce() -> T) -> (T, Vec<Written>) {
    struct Restore(Option<Vec<Written>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            WRITTEN.with(|cell| *cell.borrow_mut() = self.0.take());
        }
    }
    let restore = Restore(WRITTEN.with(|cell| cell.borrow_mut().replace(Vec::new())));
    let answer = body();
    let lines = WRITTEN.with(|cell| cell.borrow().clone().unwrap_or_default());
    drop(restore);
    (answer, lines)
}

/// A piece of furniture a painter put down, and what kind it is.
///
/// **The other half of [`Written`], and it arrived for the same
/// reason.** Recording the lines of text found captions written across
/// each other; it could not find a line of text written across a *thing*
/// -- a count sitting on the lip of its own slot, a reading laid over
/// the gauge it describes -- because the vertex list has no idea which
/// quads are a slot and which are a letter. Recording the call does.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Furniture {
    /// One square of a grid: a slot in the pack, a chest or the belt.
    /// Text may sit in the room [`cell_inner`] leaves and nowhere else.
    Cell,
    /// The groove a meter runs in, and the well a reading is printed in.
    /// A figure belongs in its own well; a figure lying across the
    /// *gauge* is a figure hiding the thing it is about.
    Track,
    /// A scored line: the rule under a panel's title, and any other
    /// boundary drawn with [`Painter::rule`].
    ///
    /// **The third kind, and the one that found the bug the player
    /// reported.** A rule is drawn by `panel_header` itself, so no test
    /// could ask a layout function where it was; and because it is four
    /// texels of dark stone rather than a letter, no test that compared
    /// lines of text to each other could see it either. It was being
    /// drawn straight through the bottom of every title in the game.
    Rule,
    /// A button's board ([`Painter::board`]). Its label belongs inside
    /// it; a label that crosses its edge is a word too long for the
    /// button, which is what a language with longer words finds first.
    Button,
    /// A text box ([`Painter::text_field`]): the same rule as a button.
    Field,
    /// A panel ([`Painter::panel`], [`Painter::deep_panel`]). Writing
    /// that starts on one and runs off its edge is writing the layout did
    /// not leave room for.
    Panel,
}

#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub rect: Rect,
    pub what: Furniture,
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static PLACED: std::cell::RefCell<Option<Vec<Placed>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `body` and answers every cell and groove drawn inside it.
///
/// A thread-local for [`while_recording_text`]'s reasons, and nestable
/// with it so one pass answers both -- which is what a test comparing
/// the two needs.
#[cfg(any(test, feature = "test-support"))]
pub fn while_recording_furniture<T>(body: impl FnOnce() -> T) -> (T, Vec<Placed>) {
    struct Restore(Option<Vec<Placed>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PLACED.with(|cell| *cell.borrow_mut() = self.0.take());
        }
    }
    let restore = Restore(PLACED.with(|cell| cell.borrow_mut().replace(Vec::new())));
    let answer = body();
    let placed = PLACED.with(|cell| cell.borrow().clone().unwrap_or_default());
    drop(restore);
    (answer, placed)
}

/// Whether two drawn things are on top of each other.
///
/// `slack` is how much they may share before it counts, and it is never
/// zero in a caller: a glyph cell carries two rows of descender space
/// most lines leave empty, and two widgets that are exactly edge to edge
/// come out a last-bit apart. One function so the eight guards that ask
/// this question ask it the same way -- they were eight copies of the
/// same four comparisons, and two of the copies had a `<=` where the
/// others had a `<`.
#[cfg(any(test, feature = "test-support"))]
pub fn crossing(a: Rect, b: Rect, slack: f32) -> bool {
    a.x0 < b.x1 - slack && a.x1 > b.x0 + slack && a.y0 < b.y1 - slack && a.y1 > b.y0 + slack
}

/// Whether `inner` is wholly inside `outer`, give or take `slack`.
///
/// The other half of [`crossing`]: a label on a button is *supposed* to
/// be over it, and what tells the two cases apart is this.
#[cfg(any(test, feature = "test-support"))]
pub fn holds(outer: Rect, inner: Rect, slack: f32) -> bool {
    inner.x0 >= outer.x0 - slack
        && inner.x1 <= outer.x1 + slack
        && inner.y0 >= outer.y0 - slack
        && inner.y1 <= outer.y1 + slack
}

/// How far below a line's own box its ink actually stops.
///
/// A [`Written`] box is the whole glyph cell, descenders included, and a
/// heading in capitals puts no ink in the bottom two rows of it. A guard
/// that measured the box against the thing under it would fail on every
/// caption in the game for two rows of nothing; one that ignored the
/// rows would miss a `y` hanging into a slot. This is the allowance, and
/// it is the pair `hud` and the pack's slot watchdog already used.
#[cfg(any(test, feature = "test-support"))]
pub fn descender_slack(scale: f32) -> f32 {
    PIXEL * scale * (crate::font::GLYPH_HEIGHT - crate::font::CAP_HEIGHT) as f32
}

#[cfg(any(test, feature = "test-support"))]
fn record_furniture(rect: Rect, what: Furniture) {
    PLACED.with(|cell| {
        if let Some(list) = cell.borrow_mut().as_mut() {
            list.push(Placed { rect, what });
        }
    });
}

impl Default for Painter {
    fn default() -> Self {
        Self::new(FontAtlas::for_test())
    }
}

impl Painter {
    /// A painter in the sheet's world material.
    ///
    /// **The sheet's, not a named theme.** This was `Theme::STONE`
    /// written out here, so the belt, the chat, the death screen and
    /// every other screen built through `new` or `onto` stayed stone
    /// whatever `[material] world` said -- one interface on the screens
    /// that asked the sheet and another on the ones that did not.
    pub fn new(font: FontAtlas) -> Self {
        let theme = crate::style::theme(crate::style::Surface::World);
        crate::style::writing_on(theme.is_light());
        Self {
            vertices: Vec::new(),
            font,
            theme,
            skin: skin(),
            content: 1.0,
            screen: None,
        }
    }

    /// A painter that appends to a list the caller already owns.
    ///
    /// The interface is rebuilt into one persistent vertex list rather
    /// than a fresh `Vec` per widget per frame -- see the UI block in
    /// `main` -- and this is how a builder gets hold of it: take the
    /// list with `mem::take`, paint onto it, hand it back with
    /// `into_vertices`. The capacity survives the round trip, which is
    /// the point.
    pub fn onto(
        font: FontAtlas,
        vertices: Vec<UiVertex>,
    ) -> Self {
        let theme = crate::style::theme(crate::style::Surface::World);
        crate::style::writing_on(theme.is_light());
        Self {
            vertices,
            font,
            theme,
            skin: skin(),
            content: 1.0,
            screen: None,
        }
    }

    /// The same, in the menu's skin. See `Theme`.
    pub fn onto_themed(
        font: FontAtlas,
        vertices: Vec<UiVertex>,
        theme: Theme,
    ) -> Self {
        crate::style::writing_on(theme.is_light());
        Self {
            vertices,
            font,
            theme: theme.styled(),
            skin: skin(),
            content: 1.0,
            screen: None,
        }
    }

    /// The same, lettering its widgets for a screen this much bigger
    /// than the desktop. See the `content` field.
    pub fn with_content(mut self, content: f32) -> Self {
        if content.is_finite() && content >= 1.0 {
            self.content = content;
        }
        self
    }

    /// The same, told what window it is drawing for. See [`Screen`].
    pub fn on_screen(mut self, screen: Screen) -> Self {
        self.screen = Some(screen);
        self
    }

    /// `scale`, raised where this painter's window would draw it under a
    /// pixel a font pixel ([`Screen::legible`]). For text with room to grow
    /// only; unchanged on a painter that was not told its window.
    pub fn legible(&self, scale: f32) -> f32 {
        self.screen.map_or(scale, |screen| screen.legible(scale))
    }

    /// What this painter is drawing with, for a screen that needs a
    /// colour the widgets do not offer.
    pub fn theme(&self) -> Theme {
        self.theme
    }

    /// How much bigger than the desktop this painter letters its widgets.
    pub fn content(&self) -> f32 {
        self.content
    }

    pub fn into_vertices(self) -> Vec<UiVertex> {
        self.vertices
    }

    pub fn quad(&mut self, rect: Rect, colour: [f32; 4]) {
        for position in [
            [rect.x0, rect.y0],
            [rect.x1, rect.y0],
            [rect.x1, rect.y1],
            [rect.x0, rect.y0],
            [rect.x1, rect.y1],
            [rect.x0, rect.y1],
        ] {
            self.vertices.push(UiVertex {
                position,
                uv: [0.0, 0.0],
                tex_layer: UNTEXTURED,
                tint: colour,
            });
        }
    }

    /// A rectangle whose colour changes from top to bottom.
    ///
    /// The UI vertex carries its own tint and the hardware interpolates
    /// it across the triangle, so a gradient costs exactly what a flat
    /// quad costs -- the same six vertices, with two of the four corners
    /// given a different colour. That is worth knowing, because it is
    /// the difference between a panel that looks like a rectangle of
    /// paint and one that looks like a surface with light falling on it,
    /// and it is free.
    /// Two colours down a quad: the HUD's meters, lit from above
    /// (`hud::lit_fill`).
    pub fn vgradient(&mut self, rect: Rect, top: [f32; 4], bottom: [f32; 4]) {
        for (position, colour) in [
            ([rect.x0, rect.y0], bottom),
            ([rect.x1, rect.y0], bottom),
            ([rect.x1, rect.y1], top),
            ([rect.x0, rect.y0], bottom),
            ([rect.x1, rect.y1], top),
            ([rect.x0, rect.y1], top),
        ] {
            self.vertices.push(UiVertex {
                position,
                uv: [0.0, 0.0],
                tex_layer: UNTEXTURED,
                tint: colour,
            });
        }
    }

    /// One rectangle of a picture onto one rectangle of the screen.
    ///
    /// `v` runs down the picture and `y` runs up the screen, so the top
    /// edge of the quad takes the *smaller* v. Getting that backwards
    /// draws the whole interface upside down -- the same trap the block
    /// face UVs carry, and the reason `hotbar::push_quad` says so too.
    pub fn picture(&mut self, rect: Rect, layer: u32, (u0, v0, u1, v1): (f32, f32, f32, f32), tint: [f32; 4]) {
        for (position, uv) in [
            ([rect.x0, rect.y0], [u0, v1]),
            ([rect.x1, rect.y0], [u1, v1]),
            ([rect.x1, rect.y1], [u1, v0]),
            ([rect.x0, rect.y0], [u0, v1]),
            ([rect.x1, rect.y1], [u1, v0]),
            ([rect.x0, rect.y1], [u0, v0]),
        ] {
            self.vertices.push(UiVertex {
                position,
                uv,
                tex_layer: layer,
                tint,
            });
        }
    }

    /// One of the interface's marks (a game's stomach, its drop of
    /// water), whole, over `rect`, in its own colours.
    ///
    /// Untinted: a mark is a drawing
    /// whose colours are the drawing -- a pink stomach multiplied by the
    /// leather's brown would be a brown stomach. Answers whether it drew,
    /// so a painter with no skin (every test, `Skin::NONE`) can fall back
    /// to the five-cell mark it had before there were pictures.
    #[must_use]
    pub fn mark(&mut self, rect: Rect, piece: impl Mark) -> bool {
        self.mark_tinted(rect, piece, [1.0, 1.0, 1.0, 1.0])
    }

    /// The same, multiplied by `tint`: a mark greyed with the control it
    /// labels (a tab that cannot be opened) without a second picture.
    #[must_use]
    pub fn mark_tinted(&mut self, rect: Rect, piece: impl Mark, tint: [f32; 4]) -> bool {
        let Some(layer) = self.skin.layer(piece) else {
            return false;
        };
        self.picture(rect, layer, (0.0, 0.0, 1.0, 1.0), tint);
        true
    }

    /// A hairline divider across a panel, in the panel's own edge colour
    /// whatever the caller asked for: a divider is the quietest line on
    /// the screen. It was a groove four skin texels deep -- the loudest
    /// line on every stone panel, drawn under every title.
    pub fn rule(&mut self, x0: f32, x1: f32, y: f32, _colour: [f32; 4]) {
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(Rect::new(x0, y - RULE_THICKNESS / 2.0, x1, y + RULE_THICKNESS / 2.0), Furniture::Rule);
        self.quad(Rect::new(x0, y - HAIR / 2.0, x1, y + HAIR / 2.0), self.theme.light);
    }

    /// A hollow rectangle: four thin quads rather than a filled one
    /// behind the content, so a border can sit over any background.
    pub fn border(&mut self, rect: Rect, thickness: f32, colour: [f32; 4]) {
        let t = thickness;
        self.quad(Rect::new(rect.x0 - t, rect.y1, rect.x1 + t, rect.y1 + t), colour);
        self.quad(Rect::new(rect.x0 - t, rect.y0 - t, rect.x1 + t, rect.y0), colour);
        self.quad(Rect::new(rect.x0 - t, rect.y0, rect.x0, rect.y1), colour);
        self.quad(Rect::new(rect.x1, rect.y0, rect.x1 + t, rect.y1), colour);
    }

    /// A frame of two hairlines, one dark and one pale.
    ///
    /// ## Why two lines and not one
    ///
    /// Because a single line has one brightness and the world behind it
    /// has all of them. Measured with [`contrast`] on the composite: a
    /// pale hairline over snow comes to **1.02:1** -- it is not a faint
    /// line there, it is no line at all -- and a dark one disappears
    /// just as completely against a lit cave floor.
    ///
    /// A dark line and a pale line side by side cannot both vanish into
    /// the same colour, because they are at opposite ends of the range
    /// the background has to sit somewhere inside. Whatever is behind
    /// them, one of the two is showing; the pair reads as an edge even
    /// when only half of it is doing the work.
    ///
    /// The dark line goes *outside* the pale one. Terrain is more often
    /// bright than black -- sky, sand, snow, grass in daylight -- so the
    /// line that meets the world first should be the one that survives
    /// brightness, and the pale line then has a dark ground of its own
    /// to sit against.
    ///
    /// This is what the thumb controls are drawn out of. It replaces a
    /// filled slab, which was legible and cost a piece of the world for
    /// every button; see `hud::touch_controls`.
    pub fn hairline_frame(
        &mut self,
        rect: Rect,
        thickness: f32,
        dark: [f32; 4],
        light: [f32; 4],
    ) {
        // Outward from the rectangle, so the box a player is told to aim
        // at is the box that was hit-tested -- the frame is drawn around
        // it rather than eating into it.
        self.border(Rect::new(
            rect.x0 - thickness,
            rect.y0 - thickness,
            rect.x1 + thickness,
            rect.y1 + thickness,
        ), thickness, dark);
        self.border(rect, thickness, light);
    }

    /// Covers the whole screen, whatever its shape.
    ///
    /// Authored deliberately far outside the visible range: the aspect
    /// divide shrinks x, so a quad that merely reached ±1 would leave
    /// bare strips down the sides of a wide window.
    pub fn scrim(&mut self, colour: [f32; 4]) {
        self.quad(Rect::new(-8.0, -8.0, 8.0, 8.0), colour);
    }

    /// A list row: a name, and a smaller detail line under it.
    ///
    /// Stacked by the font's own metrics and centred as a block. The
    /// obvious-looking alternative -- centre the name in the top half of
    /// the row and the detail in the bottom half -- is what this did
    /// before, and it only worked while the font had no descenders. The
    /// cell is now two rows taller than the cap height, so the name no
    /// longer fitted in its half and hung out of the top of the row.
    ///
    /// Both lines are shortened to fit the row's width, so a long name
    /// ends in `..` inside the panel rather than running out of it.
    ///
    /// `content` is how big the writing on this screen is against the
    /// desktop's -- see `Layout::content`. Passed rather than derived
    /// from the row's height, for the reason `RowStyle` gives: on a
    /// phone a row is as tall as a finger, which is not how tall the
    /// writing wants to be.
    #[allow(clippy::too_many_arguments)] // a row, two strings, two colours and a size
    pub fn row_labels(
        &mut self,
        rect: Rect,
        pad: f32,
        name: &str,
        name_colour: [f32; 4],
        detail: &str,
        detail_colour: [f32; 4],
        content: f32,
    ) {
        let name_scale = content;
        let detail_scale = content * 0.8;
        let gap = 0.005 * content;

        let name_cell = cell_height(name_scale);
        let detail_cell = cell_height(detail_scale);
        let block = name_cell + gap + detail_cell;

        // Top of the block, centred vertically in the row.
        let top = rect.centre_y() + block / 2.0;
        let available = (rect.x1 - rect.x0 - pad * 2.0).max(0.0);

        self.text(
            &fit(name, name_scale, available),
            rect.x0 + pad,
            top,
            name_scale,
            name_colour,
        );
        self.text(
            &fit(detail, detail_scale, available),
            rect.x0 + pad,
            top - name_cell - gap,
            detail_scale,
            detail_colour,
        );
    }

    /// A menu's panel: the slab, with the shadow it casts.
    ///
    /// **The shadow is new to the menus and old to the pack.** The pack,
    /// a chest and a station have always lain on the world with a shadow
    /// under them (`deep_panel`); the menus' panels were drawn flush with
    /// the dark behind them, so the same stone read as an object on one
    /// screen and as a hole cut in the wallpaper on the next. One panel,
    /// one way of standing on what is behind it.
    pub fn panel(&mut self, rect: Rect) {
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(rect, Furniture::Panel);
        self.shadow(rect);
        self.slab(rect, self.theme.panel);
    }

    /// What a panel casts, down and to the right of it, in two steps: a
    /// soft wide one and a darker one close in. One step was a flat dark
    /// copy of the panel showing past its corner -- a second panel, not
    /// a shadow; two is the least that reads as light falling off.
    fn shadow(&mut self, rect: Rect) {
        const FAR: [f32; 4] = [0.0, 0.0, 0.0, 0.22];
        const NEAR: [f32; 4] = [0.0, 0.0, 0.0, 0.30];
        let at = |by: f32| Rect::new(rect.x0 + by, rect.y0 - by, rect.x1 + by, rect.y1 - by);
        self.quad(at(SHADOW_OFFSET), FAR);
        self.quad(at(SHADOW_OFFSET / 2.0), NEAR);
    }

    /// A note beside the pointer: a few lines in a dark box, kept inside
    /// `bounds`.
    ///
    /// **One tooltip for the whole game, and it is here because there
    /// was one and it was not.** The box, its colours, its padding and
    /// the arithmetic that keeps it on screen lived in
    /// `inventory_screen`, where the chest and the hearth reached into
    /// it by name; anything outside that file -- a menu row, a map mark
    /// -- had the choice of a second copy or no note at all, and a
    /// second copy of a tooltip is a second tooltip that looks slightly
    /// wrong.
    ///
    /// ## The rules it keeps
    ///
    /// * **Up and to the right of the pointer**, then pulled back inside
    ///   `bounds` at *both* ends. A note wider than the room to the
    ///   right used to slide left with nothing stopping it sliding past
    ///   the panel's own edge.
    /// * **`bounds` is the band a note is allowed, not the whole
    ///   panel.** The caller decides: on the pack it is the content
    ///   band, because a note taken from the top row of the recipe grid
    ///   was drawn over the tab strip and hid the word RUCKSACK
    ///   completely. A tooltip explains a control; covering a different
    ///   control to do it is the one thing it may not do.
    /// * **The hairline comes out of the room rather than being added to
    ///   the box**, because `border` draws *outside* the rectangle it is
    ///   given: a note flush against the edge would hang its own outline
    ///   two thousandths past it.
    ///
    /// Written in the dark skin's ink whichever theme the painter is
    /// carrying: the plate is dark, and a note that inherited a stone
    /// panel's ink was black text on a black box.
    pub fn note(&mut self, cursor: (f32, f32), lines: &[(String, [f32; 4])], bounds: Rect) {
        if lines.is_empty() {
            return;
        }
        let scale = note_scale();
        let width = lines
            .iter()
            .map(|(text, _)| ink_width(text, scale))
            .fold(0.0, f32::max)
            + 0.020;
        let line_height = cell_height(scale) + 0.006;
        // Padding at both ends, and enough of it: the last line's
        // descenders were sitting on the bottom edge of the box.
        let height = line_height * lines.len() as f32 + 0.020;
        let x0 = (cursor.0 + 0.014)
            .min(bounds.x1 - width - NOTE_EDGE)
            .max(bounds.x0 + NOTE_EDGE);
        let y0 = (cursor.1 + 0.012)
            .min(bounds.y1 - height - NOTE_EDGE)
            .max(bounds.y0 + NOTE_EDGE);
        let rect = Rect::new(x0, y0, x0 + width, y0 + height);
        self.quad(rect, NOTE_BACK);
        self.border(rect, NOTE_EDGE, NOTE_FRAME);
        for (n, (text, colour)) in lines.iter().enumerate() {
            self.text(
                text,
                rect.x0 + 0.010,
                rect.y1 - 0.010 - n as f32 * line_height,
                scale,
                *colour,
            );
        }
    }

    /// A panel's face: a flat fill with the panel's edge a hairline
    /// inside it. See `ui::style`, "Charcoal", for the stone, hide and
    /// clay this replaced.
    pub fn slab(&mut self, rect: Rect, face: [f32; 4]) {
        self.flat_box(rect, face, self.theme.light);
    }

    /// A surface with no picture: a fill and a hairline. A raised thing is
    /// outlined in the panel's edge, a hollow in the recess's darker one --
    /// depth by value, not by a lit side and a shaded side.
    fn bevelled(&mut self, rect: Rect, face: [f32; 4], raised: bool) {
        let edge = if raised { self.theme.light } else { self.theme.well_light };
        self.flat_box(rect, face, edge);
    }

    /// A flat fill with a hairline drawn *inside* its edge.
    ///
    /// Inside, so the box a player sees is the box that was hit-tested
    /// and two boxes laid edge to edge do not overlap by a line -- the
    /// overflow sweep reads the rectangle, not the ink.
    pub fn flat_box(&mut self, rect: Rect, fill: [f32; 4], edge: [f32; 4]) {
        self.quad(rect, fill);
        let t = HAIR.min(rect.width() / 4.0).min(rect.height() / 4.0).max(0.0);
        self.quad(Rect::new(rect.x0, rect.y1 - t, rect.x1, rect.y1), edge);
        self.quad(Rect::new(rect.x0, rect.y0, rect.x1, rect.y0 + t), edge);
        self.quad(Rect::new(rect.x0, rect.y0 + t, rect.x0 + t, rect.y1 - t), edge);
        self.quad(Rect::new(rect.x1 - t, rect.y0 + t, rect.x1, rect.y1 - t), edge);
    }

    /// Where the keyboard or a gamepad is: two hairlines of the accent
    /// *outside* the control.
    ///
    /// **Its own mark, not the hover's.** The menus showed arrow-key
    /// focus by lighting the button exactly as the pointer does, and a
    /// player who had touched both could not tell which one Enter would
    /// press (Xbox accessibility guideline 113: focus is always visible,
    /// and not by a change of colour alone). Outside the rectangle, so it
    /// never covers the label.
    pub fn focus_ring(&mut self, rect: Rect) {
        self.border(rect, HAIR * 2.0, self.theme.accent);
    }

    /// A hollow cut into the panel: a slot's floor, a field, a groove.
    ///
    /// A group's floor (`tray`) and a list's row are bands rather than
    /// holes: a fill and no line, so a screen of forty rows is not forty
    /// rectangles drawn round forty labels.
    pub fn well(&mut self, rect: Rect, face: [f32; 4]) {
        if face == self.theme.tray || face == self.theme.row || face == self.theme.row_selected {
            self.quad(rect, face);
            return;
        }
        self.bevelled(rect, face, false);
    }

    /// One square of a grid: a recess with a hairline edge, all of it
    /// inside the rectangle the screen hit-tests.
    pub fn cell(&mut self, rect: Rect, face: [f32; 4]) {
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(rect, Furniture::Cell);
        self.bevelled(rect, face, false);
    }

    /// The groove a meter runs in: a recess, flat. The fill, the hairline
    /// and the mark are drawn over it by the caller.
    pub fn track(&mut self, rect: Rect, colour: [f32; 4]) {
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(rect, Furniture::Track);
        self.quad(rect, colour);
    }

    /// A ring drawn just inside a cell: the square in hand, the one picked
    /// up from, an ingredient the recipe under the pointer wants.
    ///
    /// **A ring, not a wash.** A wash over the cell sits over the thing in
    /// it; a ring two hairlines thick says "this one" round its edge and
    /// leaves the picture and its count alone -- the way Valheim marks the
    /// selected square, in its one warm colour.
    pub fn cell_ring(&mut self, rect: Rect, colour: [f32; 4]) {
        let t = (HAIR * 2.0).min(rect.width() / 4.0).min(rect.height() / 4.0);
        self.border(Rect::new(rect.x0 + t, rect.y0 + t, rect.x1 - t, rect.y1 - t), t, colour);
    }

    /// A panel with something under it and light on it.
    ///
    /// Three things, and each one is a quad or two:
    ///
    /// * **A shadow**, offset down and to the right, so the panel reads
    ///   as being *over* the world rather than cut into it. This is most
    ///   of the effect: a flat rectangle on a busy background is a hole,
    ///   and a rectangle with a shadow is an object.
    /// * **A gradient**, lighter at the top. Every real surface is, and
    ///   at this size the eye reads a flat fill as unfinished long
    ///   before it can say why.
    /// * **Two borders**, a dark one outside and a bright one inside,
    ///   which is what an edge with a thickness looks like.
    ///
    /// Used by every screen that is a slab of interface over the game --
    /// the inventory, the chest, the death screen -- so they cannot
    /// drift into looking like three different games.
    pub fn deep_panel(&mut self, rect: Rect) {
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(rect, Furniture::Panel);
        // A shadow under it, and then the slab. The shadow is what makes
        // it an object lying on the world rather than a hole cut in it;
        // the bevel does the rest.
        self.shadow(rect);
        self.slab(rect, self.theme.panel);
    }

    /// `indent` pushes the title right to make room for something.
    ///
    /// That something was the way out. The screens that could be opened
    /// carried an `X` in the left of their header, and a title written from
    /// the band's own edge was a title written underneath it: the pack read
    /// `XIVENTORY` the first time the two were drawn together. The chest
    /// and then the pack lost their `X` (see `inventory_screen::Intent::Close`),
    /// so every caller passes nothing today; the parameter stays for the
    /// next thing that has to stand in front of a title, which is cheaper
    /// than rediscovering `XIVENTORY`.
    ///
    /// An indent rather than a shorter band, because the band is the
    /// panel's full width and the title is the only thing that has to
    /// move.
    pub fn panel_header(
        &mut self,
        panel: Rect,
        title: &str,
        height: f32,
        indent: f32,
    ) -> f32 {
        // **No band.** A title bar with its own fill and its own edge is
        // a window chrome, and this is a slab of stone with a word
        // printed on it -- which is what every interface of this kind
        // does, and the reason they never look dated.
        // **Inside the frame, not inside the old bevel.** The band used
        // to start one bevel in -- eight thousandths -- and the title
        // eight and a half more, which cleared a three-pixel edge and
        // nothing else. The panel has a stitched frame now, and a title
        // measured against the bevel would be a title printed across it.
        // Derived from [`PANEL_BORDER`] rather than typed, so it moves
        // if the frame ever does.
        // `max` so that a caller asking for a band shallower than the
        // frame gets a band of nothing rather than one turned inside
        // out: `Rect` keeps whatever corners it is given, and an
        // upside-down rectangle draws its text at the wrong end of the
        // panel instead of failing.
        let band = Rect::new(
            panel.x0 + PANEL_BORDER,
            panel.y1 - height,
            panel.x1 - PANEL_BORDER,
            (panel.y1 - PANEL_BORDER).max(panel.y1 - height),
        );
        // Where the rule goes, worked out before the title rather than
        // after it, because the title is centred in what the rule leaves.
        let rule_y = band.y0 + RULE_THICKNESS / 2.0;
        // **The room above the rule, not the whole band.** Centring the
        // title in the band counted the rule's own four texels as room
        // for letters, and on every panel in the game the band was
        // shallow enough that the line came out through the bottom of
        // the word: `CHEST` and `KILN` sat *on* their rules, and the
        // pack's `ИНВЕНТАРЬ` was cut by a fifth of its cap height. It is
        // the kind of mistake that is invisible in the arithmetic --
        // both numbers are "inside the band" -- and immediately obvious
        // in a PNG, which is how it was found and what `ui/snapshot.rs`
        // is for.
        //
        // The `min` is for a caller whose band is shallower than
        // [`title_band()`], where the rule's own top would be above the
        // band's ceiling: the room for words is then nothing rather than
        // a rectangle turned inside out, and the title comes out at the
        // top of the band instead of at the wrong end of the panel.
        // There is a test on each screen saying no caller is in that
        // position.
        let words = Rect::new(band.x0, (rule_y + RULE_THICKNESS / 2.0).min(band.y1), band.x1, band.y1);
        // **Through the style sheet**: the title's size and colour are
        // its role's, and an override on `<screen>.title` moves or
        // restyles it on this screen alone.
        let (scale, accent) = crate::style::text_of("title", title_scale(), self.theme.accent);
        let cap = PIXEL * scale * CAP_HEIGHT as f32;
        let at = Rect::new(band.x0 + 0.008 + indent, words.centre_y() - cap / 2.0, band.x1, words.centre_y() + cap / 2.0);
        let Some(at) = crate::style::place("title", at) else {
            self.rule(band.x0, band.x1, rule_y, self.theme.dark);
            return band.y0;
        };
        self.text(
            title,
            at.x0,
            at.y1,
            scale,
            // **The accent, not the ink**, which is what the accent is
            // for: "the one colour that is not grey -- a heading, a
            // chosen row, a full stack". Written in ink, the title of a
            // screen was the same colour as the hint line at the bottom
            // of it, and these screens had no hierarchy at all -- a
            // player looking for what they had opened had to read the
            // words to find out. It was written in ink because on the
            // old stone the accent was a 2.24:1 brown that would have
            // been *less* readable than the ink; now that it is the
            // menu's amber, a heading can look like one.
            accent,
        );
        // A scored line under the title, sitting wholly inside the band.
        //
        // **Above the line the caller is given, never on it.** What this
        // answers is where the content starts, and a rule centred on
        // that line would take its lower half out of the content's first
        // row -- which on the hearth is the word over the fuel slot.
        self.rule(band.x0, band.x1, rule_y, self.theme.dark);
        band.y0
    }

    /// Draws `text` with its left edge at `left` and its *top* at `top`.
    ///
    /// One textured quad per character, sampling that character's layer
    /// of the font atlas. This used to emit a quad per *lit pixel* --
    /// about twelve per character -- which made the debug panel forty
    /// thousand vertices a frame and cost more frame time than the world
    /// behind it. See `texture::FontAtlas`.
    pub fn text(&mut self, text: &str, left: f32, top: f32, scale: f32, colour: [f32; 4]) {
        // The box this line occupies, kept so a test can ask what
        // overlaps what. See `while_recording_text`.
        #[cfg(any(test, feature = "test-support"))]
        if !text.trim().is_empty() {
            WRITTEN.with(|cell| {
                if let Some(lines) = cell.borrow_mut().as_mut() {
                    lines.push(Written {
                        rect: Rect::new(left, top - cell_height(scale), left + ink_width(text, scale), top),
                        text: text.to_string(),
                        scale,
                    });
                }
            });
        }
        // **On the pixel grid, when the letters are a whole number of
        // pixels**: then every font pixel is a whole screen pixel, and only
        // where the line starts decides whether each one lands on a pixel or
        // across two. Centred text starts wherever half its width puts it --
        // `there are stones lying on the ground` at 1:1 began half a pixel
        // into one, and every stem came out two grey columns. At any other
        // size the four reads in `hotbar.wgsl` are already what keeps the
        // strokes even, and nothing is moved. See `Screen`.
        let (left, top) = match self.screen {
            Some(screen)
                if screen.ungrown()
                    && screen.font_pixel(scale) > 0.999
                    && (screen.font_pixel(scale) - screen.font_pixel(scale).round()).abs() < 1e-3 =>
            {
                (screen.snap_x(left), screen.snap_y(top))
            }
            _ => (left, top),
        };
        let px = PIXEL * scale;
        let advance = (GLYPH_WIDTH + GLYPH_SPACING) as f32 * px;
        // The quad is the glyph's whole column of the cell: from the two
        // rows of marks over the cap line (`font::ABOVE`) down through the
        // descenders. `top` stays the cap line, which is what every caller
        // has always meant by it -- the marks over `Ё` and `Ś` hang into
        // the leading above rather than pushing the line down.
        let (w, above, below) = (GLYPH_WIDTH as f32 * px, ABOVE as f32 * px, GLYPH_HEIGHT as f32 * px);
        let mut x = left;

        for c in text.chars() {
            // A space has nothing lit, so drawing it is a quad that can
            // only cost bandwidth. Text is mostly spaces in a column of
            // aligned labels.
            if c != ' ' {
                // Where the glyph sits: a layer, and a corner within it.
                // Glyphs share a layer -- see `FontAtlas` for why -- so
                // the quad's texture coordinates start at that corner
                // rather than at the origin.
                let (layer, u0, v0) = self.font.place(c);
                let (u1, v1) = (u0 + self.font.u_max, v0 + self.font.v_max);
                let rect = Rect::new(x, top - below, x + w, top + above);
                for (position, uv) in [
                    ([rect.x0, rect.y0], [u0, v1]),
                    ([rect.x1, rect.y0], [u1, v1]),
                    ([rect.x1, rect.y1], [u1, v0]),
                    ([rect.x0, rect.y0], [u0, v1]),
                    ([rect.x1, rect.y1], [u1, v0]),
                    ([rect.x0, rect.y1], [u0, v0]),
                ] {
                    self.vertices.push(UiVertex {
                        position,
                        uv,
                        tex_layer: layer,
                        tint: colour,
                    });
                }
            }
            x += advance;
        }
    }

    pub fn text_centred(&mut self, text: &str, centre_x: f32, top: f32, scale: f32, colour: [f32; 4]) {
        self.text(text, centre_x - ink_width(text, scale) / 2.0, top, scale, colour);
    }

    /// Text vertically centred inside `rect`, at its horizontal centre.
    pub fn label_in(&mut self, rect: Rect, text: &str, scale: f32, colour: [f32; 4]) {
        // Centred on the cap height rather than the whole cell: two of
        // the nine rows are descender space that is empty for most
        // characters, and counting them sits every label visibly low.
        let cap = PIXEL * scale * CAP_HEIGHT as f32;
        let top = rect.centre_y() + cap / 2.0;
        self.text_centred(text, rect.centre_x(), top, scale, colour);
    }

    /// A label in two tones, for writing over the world.
    ///
    /// The same argument as [`hairline_frame`](Self::hairline_frame),
    /// applied to letters: a pale glyph over snow measures 1.03:1
    /// against the snow, so what makes it readable is not its own
    /// colour but the dark copy one pixel behind it tracing its shape.
    /// Whatever the world is doing, one of the two strokes is showing.
    ///
    /// One pixel of offset and no more. It is a shadow that says "there
    /// is an edge here", not a drop shadow that says "this is floating"
    /// -- at two the letters look embossed and at three they look like
    /// two labels.
    pub fn label_in_two_tones(
        &mut self,
        rect: Rect,
        text: &str,
        scale: f32,
        dark: [f32; 4],
        light: [f32; 4],
    ) {
        let cap = PIXEL * scale * CAP_HEIGHT as f32;
        let top = rect.centre_y() + cap / 2.0;
        let shadow = PIXEL * scale;
        self.text_centred(text, rect.centre_x() + shadow, top - shadow, scale, dark);
        self.text_centred(text, rect.centre_x(), top, scale, light);
    }

    /// Text vertically centred inside `rect`, aligned to its left edge
    /// plus `pad`.
    pub fn label_left(&mut self, rect: Rect, text: &str, pad: f32, scale: f32, colour: [f32; 4]) {
        let cap = PIXEL * scale * CAP_HEIGHT as f32;
        let top = rect.centre_y() + cap / 2.0;
        self.text(text, rect.x0 + pad, top, scale, colour);
    }

    /// A clickable button. `hovered` comes from hit-testing the same
    /// rectangle against the cursor, so what lights up is by construction
    /// what a click would activate.
    pub fn button(&mut self, rect: Rect, text: &str, hovered: bool, enabled: bool) {
        // A smaller slab of the same stone, with the same bevel: raised
        // when it can be pressed, and washed out when it cannot. The
        // hover state lightens the face rather than adding an outline,
        // because an outline on a bevelled thing is a third edge.
        self.pressable(rect, text, if hovered { Press::Hovered } else { Press::Idle }, enabled);
    }

    /// The one button on a screen that does what the screen is for --
    /// PLAY, CREATE, CONNECT, SAVE: the amber's brown behind it, an
    /// amber outline, its word in amber.
    ///
    /// **One a screen, or the amber stops meaning anything.** Every other
    /// button is an outline in grey; this is the one the eye lands on
    /// first, the way a survival game's crafting card puts its CRAFT
    /// button in its one warm colour.
    ///
    /// **Not a slab of amber with dark letters**, which was tried first:
    /// this font's strokes are a single texel, and dark one-texel strokes
    /// on a bright fill thin to nothing -- CREATE read as an orange bar
    /// with a smudge on it. Pale-on-dark keeps the letters as heavy as
    /// every other word on the screen.
    ///
    /// A disabled primary draws an ordinary disabled button -- an amber
    /// button that cannot be pressed is the loudest lie on the screen.
    pub fn primary(&mut self, rect: Rect, text: &str, press: Press, enabled: bool) {
        if !enabled {
            self.pressable(rect, text, press, enabled);
            return;
        }
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(rect, Furniture::Button);
        let fill = match press {
            Press::Idle => self.theme.row_selected,
            Press::Hovered => {
                let [r, g, b, _] = self.theme.row_selected;
                [r * 1.6, g * 1.6, b * 1.6, 1.0]
            }
            Press::Held => self.theme.disabled,
        };
        self.flat_box(rect, fill, self.theme.accent);
        let (words, scale) = button_words(rect, text, self.content);
        let text = words.as_str();
        self.label_in(rect, text, scale, self.theme.accent);
    }

    /// One entry of a menu that is a list of places to go -- the main
    /// menu, the pause menu: **a word, not a plate**.
    ///
    /// Valheim's menus, and most survival games' after it: the entries
    /// are words over the scene, and the one under the pointer or the
    /// arrow keys is lit -- an amber bar down its left edge, the amber's
    /// brown behind it, the word in amber. Five outlined boxes stacked
    /// up are a form, and the main menu is not a form; the outline is
    /// kept for buttons that sit among other things (OK, CANCEL, the
    /// settings' switches), where it is what tells them from the text.
    ///
    /// The rectangle is the whole row, finger-high on a phone, and it is
    /// the rectangle hit-tested: only the drawing is lighter.
    pub fn menu_item(&mut self, rect: Rect, text: &str, press: Press, enabled: bool, label_scale: f32) {
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(rect, Furniture::Button);
        let lit = enabled && press != Press::Idle;
        if lit {
            let fill = if press == Press::Held { self.theme.disabled } else { self.theme.row_selected };
            self.quad(rect, fill);
            self.quad(Rect::new(rect.x0, rect.y0, rect.x0 + HAIR * 2.0, rect.y1), self.theme.accent);
        }
        // Nothing at rest -- not even a rule between entries: a hairline
        // under each word was tried and read as a ruled form, and at half
        // a pixel it came and went from one entry to the next.
        let colour = if !enabled {
            self.theme.ink_dim
        } else if lit {
            self.theme.accent
        } else {
            self.theme.ink
        };
        let (words, scale) = button_words(rect, text, self.content);
        let (text, scale) = (words.as_str(), scale * label_scale);
        self.label_in(rect, text, scale, colour);
    }

    /// A button's face alone, for a caller that letters it itself.
    ///
    /// Five states a player can tell apart without reading the label: an
    /// outline at rest, a lighter face and a lighter outline under the
    /// pointer, a darker face ringed in the accent while held (the finger
    /// is over the label, so the ring is what shows the tap landed), and a
    /// dark face with the panel's own faint edge when it cannot be pressed.
    pub fn board(&mut self, rect: Rect, press: Press, enabled: bool) {
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(rect, Furniture::Button);
        let (fill, edge) = match (enabled, press) {
            (false, _) => (self.theme.disabled, self.theme.light),
            (true, Press::Held) => (self.theme.disabled, self.theme.accent),
            (true, Press::Hovered) => (self.theme.button_hover, self.theme.edge_hover),
            (true, Press::Idle) => (self.theme.button, self.theme.edge),
        };
        self.flat_box(rect, fill, edge);
    }

    /// The same, for a caller that knows the button is being held down.
    ///
    /// **A pressed state at all is new**, and the picture is the whole
    /// of it: `ui/button_down.png` is the same board with the light on
    /// the other two sides. A player pressing a thumb button on a phone
    /// had nothing at all to tell them the tap had landed -- the finger
    /// is over the label -- and a bevel that turns over is visible at
    /// the edge of the fingertip, which a change of fill is not.
    pub fn pressable(&mut self, rect: Rect, text: &str, press: Press, enabled: bool) {
        self.board(rect, press, enabled);
        let colour = if enabled { self.theme.ink } else { self.theme.ink_dim };
        // Fitted rather than fixed. A label wider than its button used to
        // run out of both ends of it -- see `fitted_scale`, and see the
        // settings screen in Russian, where `ВКЛ/ВЫКЛ` was half again
        // wider than the switch it was written on.
        //
        // The size is also capped by the button's *height*, not only its
        // width. A settings row is a third the height of a menu button
        // and its switch was still lettered like one, which is what made
        // the settings screen read as shouting.
        let (words, scale) = button_words(rect, text, self.content);
        let text = words.as_str();
        self.label_in(rect, text, scale, colour);
    }

    /// One tab of a strip. The page showing: the amber's brown behind it,
    /// a bar of the amber along its foot where it meets the page, and its
    /// word in the amber -- chosen is said three ways, so it reads in grey
    /// for a player who cannot tell amber from brown. The rest are
    /// buttons, because they are, lettered exactly as buttons are: the
    /// word on the page you are on must not be a different size from its
    /// neighbours.
    pub fn tab(&mut self, rect: Rect, text: &str, showing: bool, hovered: bool, enabled: bool) {
        let (words, scale) = button_words(rect, text, self.content);
        let text = words.as_str();
        if showing {
            #[cfg(any(test, feature = "test-support"))]
            record_furniture(rect, Furniture::Button);
            self.quad(rect, self.theme.row_selected);
            self.quad(Rect::new(rect.x0, rect.y0, rect.x1, rect.y0 + HAIR * 2.0), self.theme.accent);
            self.label_in(rect, text, scale, self.theme.accent);
        } else {
            self.board(rect, if hovered { Press::Hovered } else { Press::Idle }, enabled);
            let colour = if enabled { self.theme.ink } else { self.theme.ink_dim };
            self.label_in(rect, text, scale, colour);
        }
    }

    /// One row of the settings screen: a label on the left, the current
    /// value on the right, and the widgets that change it in between.
    ///
    /// Drawn as a row rather than a dialog per setting because the whole
    /// point of a settings screen is seeing what everything is set to at
    /// once -- that is the thing a config file is bad at.
    pub fn setting_row(&mut self, rect: Rect, label: &str, value: &str, enabled: bool, style: RowStyle) {
        self.well(rect, self.theme.row);
        let (label_colour, value_colour) = if enabled {
            (self.theme.ink, self.theme.accent)
        } else {
            (self.theme.ink_dim, self.theme.ink_dim)
        };
        // The label first, and fitted: a long setting name in a language
        // that spells things out -- `ДАЛЬНОСТЬ В ОДИНОЧНОЙ ИГРЕ` -- would
        // otherwise run under the reading beside it.
        //
        // **And it ends where the reading begins**, not where the
        // buttons do: the room was the row less the buttons, so a long
        // label and a long reading -- `ДАЛЬНОСТЬ ОБЪЁМНЫХ КАМНЕЙ` and
        // `4 чанка` at a large interface size -- were both "inside the
        // row" and written over each other. The reading is a number the
        // player came to read; the label gives way to it, shrinking and
        // then shortening with `..`.
        let reading_gap = 0.014 * style.text;
        // The reading has at most half of what the buttons leave of the
        // row, and is shortened past that: at size four on a 4:3 window
        // `SIMPLE ENGLISH` was wider than the row and began before it.
        let left_of_controls = (rect.width() - style.controls - reading_gap * 2.0 - 0.025).max(0.0);
        let reading_room = (style.controls - 0.05 * style.text).max(0.0).min(left_of_controls * 0.5);
        let value_size = fitted_scale(value, style.text * style.value, reading_room, 0.7);
        let value = fit(value, value_size, reading_room);
        let value = value.as_str();
        let value_width = measure(value, value_size);
        let label_room = (rect.width() - style.controls - reading_gap * 2.0 - value_width - 0.025).max(0.0);
        let label_size = fitted_scale(label, style.text, label_room, 0.7);
        let label = fit(label, label_size, label_room);
        self.label_left(rect, &label, 0.025, label_size, label_colour);

        // ...then the reading, right-aligned into the gap between the
        // label and the buttons the caller draws after. Fitted to that
        // gap rather than trusted to be short: `COBBLESTONE` is as long
        // as some of the labels.
        //
        // **A hair clear of the buttons**, which it was not: the column
        // the buttons start at was also where the reading ended, so
        // `6 chunks` and the minus button shared an edge and read as one
        // control with a number stuck to it.
        // Scaled with the writing rather than fixed: at a desktop's
        // size a hundredth of a screen reads as a gap, and beside a
        // button drawn for a finger it reads as a number stuck to it.
        self.label_left(
            Rect::new(
                rect.x1 - value_width - style.controls - reading_gap,
                rect.y0,
                rect.x1,
                rect.y1,
            ),
            value,
            0.0,
            value_size,
            value_colour,
        );
    }

    /// A scrollbar down a list's gutter: a well for the track and a thumb
    /// on it as long a share of the track as the window is of the list.
    ///
    /// **One of these, where there were four copies** -- the world list,
    /// the server list, the settings and the extensions each drew their
    /// own. What the four agreed on was the colour, and the colour was
    /// the problem: the thumb was `accent`, the amber every *reading* on
    /// the settings screen is written in, so the brightest solid shape on
    /// that screen was the one thing on it nobody reads. It is the quiet
    /// ink now: as easy to find as a help line, which is what a scrollbar
    /// is.
    ///
    /// Nothing at all when the whole list fits. A thumb as long as its
    /// track that can never move is not information; it is furniture
    /// saying "there is more" to anybody glancing at it.
    pub fn scrollbar(&mut self, track: Rect, first: usize, visible: usize, count: usize) {
        if count == 0 || count <= visible {
            return;
        }
        self.bevelled(track, self.theme.well, false);
        let span = visible as f32 / count as f32;
        let offset = first.min(count - visible) as f32 / count as f32;
        // From the top down, because a list runs down the screen and y
        // runs up it.
        let top = track.y1 - track.height() * offset;
        let thumb = self.theme.ink_dim;
        let grip = Rect::new(track.x0, top - track.height() * span, track.x1, top);
        self.quad(grip, thumb);
    }

    /// A single-line text field. `caret` shows the insertion point; it is
    /// drawn only when the field has focus, which is the only cue the
    /// player gets about where typing will go.
    pub fn field(&mut self, rect: Rect, text: &str, focused: bool, caret: bool) {
        // A value that is shown rather than edited -- a settings row, a
        // world type. `caret` is the blink, and where it goes is the
        // end, because there is nowhere else for it to be.
        let shown = crate::field::TextField::with(text);
        self.text_field(rect, &shown, "", focused, focused && caret);
    }

    /// A field with a caret in it that the player can move, a selection
    /// behind it, and a placeholder when it is empty.
    ///
    /// **The window on a long value follows the caret**, which is the
    /// one thing the old version could not do. It always showed the
    /// tail, because the caret was always at the end; walk the caret
    /// back into a thirty-character address and it disappears off the
    /// left of the box, along with the letter about to be deleted.
    pub fn text_field(
        &mut self,
        rect: Rect,
        field: &crate::field::TextField,
        placeholder: &str,
        focused: bool,
        caret: bool,
    ) {
        #[cfg(any(test, feature = "test-support"))]
        record_furniture(rect, Furniture::Field);
        // A well with writing in it. Focus is a bright rim inside the
        // well rather than a coloured frame around it -- see `button`
        // for why nothing here grows an outline.
        self.well(rect, self.theme.field);
        if focused {
            // The field being typed into is ringed in the amber, inside
            // its edge -- the same mark keyboard focus is everywhere.
            // (`border` draws outside what it is given, so it is given
            // the rectangle one hairline in.)
            let accent = self.theme.accent;
            self.border(Rect::new(rect.x0 + HAIR, rect.y0 + HAIR, rect.x1 - HAIR, rect.y1 - HAIR), HAIR, accent);
        }

        let text = field.text();
        // `usable` is the drawing's own -- the placeholder is fitted to
        // it below and the window has already been taken against it.
        let Metrics { scale, pad, usable, from, to } =
            field_metrics(rect, self.content, text, field.caret());
        if text.is_empty() {
            // The placeholder is what the field is *for*, in the field,
            // where an empty well says nothing at all. Drawn in the
            // quiet ink and never mistaken for a value: it disappears
            // the moment there is one.
            if !placeholder.is_empty() {
                let ink_dim = self.theme.ink_dim;
                // **Pushed past the caret.** Both want the same first
                // column, and the caret is as thick as a letter's
                // stroke in this font -- so drawn on top of each other
                // the hint's first character reads as a different
                // letter. Looked at in `menu_new_world.png`, where
                // "a name for this world" came out as "b name".
                let clear = if focused { PIXEL * scale * 2.0 } else { 0.0 };
                let room = (usable - clear).max(0.0);
                self.label_left(
                    rect,
                    &fit(placeholder, scale, room),
                    pad + clear,
                    scale,
                    ink_dim,
                );
            }
            if focused && caret {
                self.caret_at(rect, rect.x0 + pad, scale);
            }
            return;
        }

        let shown = &text[from..to];
        // Selection behind the writing, so the letters stay the colour
        // they were rather than being inverted -- this font is one
        // bitmap and a knocked-out glyph is a hole, not a letter.
        if let Some((low, high)) = field.selection() {
            let low = low.clamp(from, to);
            let high = high.clamp(from, to);
            if high > low {
                let x0 = rect.x0 + pad + measure(&text[from..low], scale);
                let x1 = rect.x0 + pad + measure(&text[from..high], scale);
                let half = PIXEL * scale * CAP_HEIGHT as f32 / 2.0 + PIXEL * scale;
                let accent = self.theme.accent;
                self.quad(
                    Rect::new(x0, rect.centre_y() - half, x1, rect.centre_y() + half),
                    with_alpha(accent, 0.30),
                );
            }
        }
        let ink = self.theme.ink;
        self.label_left(rect, shown, pad, scale, ink);

        if focused && caret {
            let at = field.caret().clamp(from, to);
            self.caret_at(rect, rect.x0 + pad + measure(&text[from..at], scale), scale);
        }
    }

    /// The blinking bar, wherever the caret is.
    fn caret_at(&mut self, rect: Rect, x: f32, scale: f32) {
        let x = x + PIXEL * 0.5;
        let half = PIXEL * scale * CAP_HEIGHT as f32 / 2.0;
        self.quad(
            Rect::new(x, rect.centre_y() - half, x + PIXEL * scale, rect.centre_y() + half),
            ink::accent(),
        );
    }
}

/// The same colour, at a different opacity.
///
/// A free function rather than a method, because the two callers are a
/// selection block and a focus rim and neither is worth a `Painter` to
/// work out.
fn with_alpha(colour: [f32; 4], alpha: f32) -> [f32; 4] {
    [colour[0], colour[1], colour[2], alpha]
}

/// Everything both drawing a field and clicking in one need to know.
///
/// **One function for the two of them, and it is not a tidy-up.** The
/// rule this interface is held to is that a hit-test must be the exact
/// inverse of the drawing, and here the inverse has to be right to the
/// character: a click lands on the boundary between two letters, and the
/// only way to say which two is to walk the same string at the same size
/// through the same window. Three numbers worked out twice would agree
/// until the day one of them was changed.
pub struct Metrics {
    /// How big the writing is drawn.
    pub scale: f32,
    /// Air inside the well, before the first character.
    pub pad: f32,
    /// How much width the writing has.
    pub usable: f32,
    /// The slice of the value that is on screen. See [`window`].
    pub from: usize,
    pub to: usize,
}

/// The numbers a field is drawn from, given its box and its content.
pub fn field_metrics(rect: Rect, content: f32, text: &str, caret: usize) -> Metrics {
    let pad = 0.018;
    // **Scaled to the box, not fixed.** A field on the settings screen
    // is as tall as its row, and the rows shrink to fit however many
    // settings there are -- so a fixed-size value sat taller than the
    // well it was in, with the descenders of `player` hanging through
    // the bottom bevel. The same number the settings rows use, so the
    // writing in a field matches the writing beside it.
    const FIELD_DESIGN_HEIGHT: f32 = 0.070;
    let scale = (rect.height() / FIELD_DESIGN_HEIGHT).clamp(0.5, content);
    let usable = (rect.x1 - rect.x0 - pad * 2.0).max(0.0);
    let (from, to) = window(text, caret.min(text.len()), scale, usable);
    Metrics { scale, pad, usable, from, to }
}

/// Where in the text a click at `x` landed.
///
/// **The exact inverse of [`Painter::text_field`]**, which is the rule
/// in CLAUDE.md at the one place it has to hold to a single character
/// rather than to a rectangle. Both sides ask [`field_metrics`] for the
/// size and the window, and this walks the same slice the drawing walks.
///
/// The answer is the nearest *boundary between characters*, not the
/// character the pointer is over -- so a click on the left half of a
/// letter puts the caret before it and one on the right half puts it
/// after, which is what every editor does and what a player aiming at a
/// gap between two letters is actually aiming at.
///
/// A click past either end of the visible text lands at that end, which
/// falls out of taking the nearest boundary and is also what should
/// happen: a field is clicked in the middle far more often than it is
/// clicked precisely.
pub fn caret_at_x(rect: Rect, content: f32, text: &str, caret: usize, x: f32) -> usize {
    let m = field_metrics(rect, content, text, caret);
    caret_in_run(text, m.from, m.to, m.scale, rect.x0 + m.pad, x)
}

/// The same question for a run of text that is not in a field's well.
///
/// **The chat box is the other caller**, and it is not a `text_field`:
/// it is drawn at its own fixed size on a plate of its own, with its
/// own margin. What the two share is the walk -- the window, the
/// measuring and the nearest boundary -- and sharing it is the only
/// thing that keeps two widgets' carets from being placed by two
/// slightly different rules. See `chat::Chat::tapped`.
pub fn caret_in_run(text: &str, from: usize, to: usize, scale: f32, left: f32, x: f32) -> usize {
    let mut best = from;
    let mut best_gap = (left - x).abs();
    for (index, c) in text[from..to].char_indices() {
        let at = from + index + c.len_utf8();
        let gap = (left + measure(&text[from..at], scale) - x).abs();
        if gap < best_gap {
            best_gap = gap;
            best = at;
        }
    }
    best
}

/// Which slice of a value is on screen, given where the caret is.
///
/// **Always contains the caret**, which is the whole point: a field that
/// showed the tail of the text unconditionally hides the caret the
/// moment it is walked back into a long line, and with it the character
/// about to be deleted.
///
/// Grown leftward from the caret first and rightward afterwards, so a
/// caret at the end of a long value shows the end of it -- which is
/// what the old unconditional tail did and what typing wants.
pub fn window(text: &str, caret: usize, scale: f32, usable: f32) -> (usize, usize) {
    let caret = caret.min(text.len());
    if measure(text, scale) <= usable {
        return (0, text.len());
    }
    let mut from = caret;
    for (index, _) in text[..caret].char_indices().rev() {
        if measure(&text[index..caret], scale) > usable {
            break;
        }
        from = index;
    }
    let mut to = caret;
    for (index, c) in text[caret..].char_indices() {
        let end = caret + index + c.len_utf8();
        if measure(&text[from..end], scale) > usable {
            break;
        }
        to = end;
    }
    (from, to)
}

/// Breaks text on whitespace to at most `width` characters per line.
///
/// Used for connection errors, which can be long, and a truncated one is
/// useless for working out what is wrong.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

#[cfg(test)]
#[path = "widgets_tests.rs"]
mod tests;
