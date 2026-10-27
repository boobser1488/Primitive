//! A bitmap font on a sixteen-by-sixteen cell, kept as a picture rather
//! than as code.
//!
//! One bit per pixel, sixteen rows per glyph. Covers printable ASCII,
//! Cyrillic and the Polish letters that are not already in ASCII;
//! anything else renders as a hollow box, which is visible, unlike a
//! silent skip.
//!
//! ## The cell
//!
//! ```text
//!   rows  0..1    marks over a capital (Ё Й Ć Ń Ó Ś Ź Ż)
//!   rows  2..12   cap height -- capitals and digits; the baseline is row 12
//!   rows  5..12   a small letter's x-height
//!   rows 13..15   below the baseline, for descenders
//!   cols  0..8    the glyph
//!   col   9       the gap to the next glyph (the advance is ten)
//!   cols 10..15   nothing: the cell is square, a letter is not
//! ```
//!
//! **Sixteen by sixteen because the owner asked for it** ("сделай 16 на
//! 16"), after a typewriter face he showed: slab serifs on every stem,
//! one-pixel strokes, a two-storey `a` and `g`, every letter one width.
//! The old cell was six by nine, and a slab serif does not fit a
//! five-pixel capital: a foot on an edge stem lands in the counter, which
//! is how that face's `Н` once read as `И`. Nine columns of ink carry a
//! three-pixel foot on both stems of an `H` with five pixels of counter
//! between them. `tools/textures/draw_font.py` draws it, and says why each rule is
//! the rule.
//!
//! **The text is the size it was.** The letters have five thirds as many
//! pixels, so a font pixel is three fifths of what it was (`widgets::PIXEL`)
//! -- chosen so the *advance* lands on the old one exactly: ten new pixels
//! are six old ones. Every line of text in the game is as wide as it was
//! to the thousandth, so no label that fitted stops fitting, and the
//! capitals come out a sixteenth shorter than before (eleven new pixels
//! against seven old). See `widgets::PIXEL` for the rejected alternative.
//!
//! **The marks over a capital stand above the line's box**, not inside it.
//! `top` -- what every caller of `Painter::text` hands over -- is the cap
//! line, as it always was, and a line's box runs from there down through
//! the descenders (`GLYPH_HEIGHT`, fourteen rows). The two rows over it
//! hold only the marks of `Ё Й Ć Ń Ó Ś Ź Ż`, and they hang into the
//! leading above, which is what leading is. Counting them into the box
//! would have pushed every label in the game two pixels lower than its
//! centre, for eight letters.
//!
//! Two decisions worth stating from the face before this one, because
//! both still hold.
//!
//! **Descenders are real.** A font with no room below the baseline
//! squashes `g j p q y` onto it and any word containing one -- `player`,
//! `singleplayer`, a username -- reads as though it were set in small
//! caps with a few letters wrong. The Cyrillic did not use them for years:
//! `р у д ц щ ф` all sat on the baseline, so Russian -- the language this
//! game actually ships in -- was being set in the font that argument
//! rejected. They descend.
//!
//! **The spacing is inside the cell.** Column 9 is blank in every glyph
//! rather than a gap added between glyphs, so advancing is one add and
//! text lines up on a fixed ten-pixel grid. `_` is the deliberate
//! exception: it fills all ten columns so a run of underscores joins
//! into a continuous rule, which is what an underscore is for.
//!
//! Vertical placement uses `CAP_HEIGHT`, not `GLYPH_HEIGHT`. Centring a
//! line on the full box would sit it visibly low, because the descender
//! rows are empty for all but a handful of characters.
//!
//! ## Why the font is a file
//!
//! It used to be a `match` of a hundred and seventy-nine binary
//! literals in this file, and that is where every one of the faults the
//! rewrite fixed had been able to hide. `Д`, `Щ` and `Ю` had ink in
//! the gap column and therefore touched the letter after them; `ż` floated
//! a pixel above the line its neighbours stood on; `Ą` was not an `A`
//! with an ogonek but a narrower letter borrowed from the Cyrillic `А`.
//! None of that is visible in a column of `0b100010`s, and all of it is
//! obvious the moment the font is a picture you can open.
//!
//! So the font is a picture -- the game's, and handed to [`Font::decode`]:
//! one sixteen-pixel cell per character, `SHEET_COLUMNS` cells to a row,
//! in exactly the order of `ORDER`. Ink is any texel that is not
//! transparent -- the sheet is drawn white on nothing, and the alpha is
//! what decides, so a pack may draw its font in whatever colour is
//! easiest to see in an editor without changing what the game draws.
//!
//! Which picture, and whether a file on disk beside the executable wins
//! over a copy compiled in, is the game's to decide: this crate ships no
//! letters. What it owns is the cell, the order, the decoding, and where
//! each glyph lands in a texture array ([`FontAtlas`]).
//!
//! ## What was rejected
//!
//! **Proportional widths.** An `i` in a ten-pixel advance is mostly air,
//! and per-glyph advances would tighten every line in the game. They
//! were not done, and the reason is not effort: `text_width`,
//! `ink_width`, `measure`, `fit` and `fitted_scale` all rest on the
//! advance being one constant, and so does every layout that reserves
//! room for a label -- and so does the promise that a widget is
//! hit-tested by the exact inverse of what draws it. A typewriter's
//! letters are all one width anyway; that is what the reference is.
//!
//! **A second face for titles.** There was one -- a broad-pen hand on a
//! twelve-by-eighteen grid, for the big writing -- because six by nine
//! could carry no ornament and titles wanted one. Sixteen by sixteen
//! carries the slab, and a title in the same letters at a bigger size
//! reads as the same game, the way a typewritten page has one face and
//! two sizes. It also paid for this cell: its 93 layers were more than
//! the bigger body face costs over the old one ([`FontAtlas`]).
//!
//! **A real font file -- TTF, BDF, anything parsed.** A parser, a
//! rasteriser and a dependency, in exchange for a typeface that would
//! then have to be hinted to look like anything at eleven pixels. The
//! game draws blocks of sixteen texels; its letters are pixels for the
//! same reason its stone is.
//!
//! **An open-licence pixel face.** None found with a typewriter's slab
//! covers Latin, Cyrillic with `ёйщъ` and Polish in one width. The face
//! this cell was drawn for is the game's own, under the game's asset
//! licence, and it is not in this crate: the metrics are, so that any
//! sheet drawn to them reads the same.

/// The square every glyph is drawn in, in the sheet and in the atlas.
pub const CELL: usize = 16;

/// The advance, in font pixels: the glyph's nine columns of ink and the
/// blank one that separates it from the next. Also how wide a glyph's
/// quad is drawn -- the six columns of the cell past it are never ink.
pub const GLYPH_WIDTH: usize = 10;

/// Rows of the cell over the cap line, holding only the marks over a
/// capital. A glyph's quad reaches this far above the `top` it is given.
pub const ABOVE: usize = 2;

/// Rows from the cap line down to the baseline -- what the eye reads as
/// the height of the text.
pub const CAP_HEIGHT: usize = 11;

/// The line's box: cap line to the bottom of the descenders. What a line
/// of text needs vertically (see "The marks over a capital" above).
pub const GLYPH_HEIGHT: usize = CELL - ABOVE;

/// The *cell* a glyph is packed into in the atlas: its quad, plus the gap
/// that keeps it out of its neighbour.
///
/// **One definition, because there were two and they disagreed.** The
/// atlas packs several glyphs to a layer, and three separate places
/// worked out where each one goes: the sheet that draws them, the table
/// that says where they are, and the count of how many fit. Two of the
/// three used the glyph's size and one used a cell of `+2` by `+1` --
/// which agreed only at a tile of sixteen texels. At any other pack
/// resolution the text came out reading somebody else's letters.
///
/// The gap is not decoration: the interface samples a glyph four times a
/// pixel (the interface's shader), a quarter of a pixel either side of its centre,
/// and at a pixel on the edge of a quad one of those four lands just past
/// it. One texel of nothing is what it lands in, until text is drawn four
/// times smaller than its own pixels -- and text is never drawn that small.
pub const CELL_WIDTH: usize = GLYPH_WIDTH + 1;
pub const CELL_HEIGHT: usize = CELL + 1;
/// Extra pixels between glyphs. Zero: see the module docs.
pub const GLYPH_SPACING: usize = 0;

/// One glyph: a row of bits per row of the cell, bit `CELL - 1` leftmost.
pub type Rows = [u16; CELL];

/// Every character the font draws, in the order its cells appear in the
/// sheet.
///
/// **A list rather than a range**, because the game speaks four
/// languages and their alphabets do not sit next to each other in
/// Unicode. Printable ASCII, then Cyrillic, then the Polish letters that
/// are not already in ASCII.
///
/// This is also the order of the font's slots in the texture array,
/// which is why `texture::GLYPHS` is this same constant: the sheet's
/// cells, the atlas's slots and the answer to "can the player type this"
/// are one list, and were never allowed to become three.
///
/// Adding a letter means one more cell at the end of the picture.
pub const ORDER: &str = concat!(
    " !\"#$%&'()*+,-./0123456789:;<=>?@",
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`",
    "abcdefghijklmnopqrstuvwxyz{|}~",
    "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁабвгдежзийклмнопрстуфхцчшщъыьэюяёĄąĆćĘęŁłŃńÓóŚśŹźŻż",
    // **The punctuation a Russian keyboard types**, after the letters. The
    // chat drew `№` -- Shift+3 on that layout -- as the missing box, and a
    // mod's help line with an em dash in it came up with a pink hole where
    // the dash was, in the first screenshot anybody took of a new world.
    // The game's own strings are held to the font by a test; what a player
    // or a mod types is not, so the font has to carry what they reach for.
    "—–№«»…°",
);

/// How many glyph cells there are across the font sheet.
///
/// Sixteen, so the picture is a familiar code-page shape and a glyph's
/// place in it can be counted on two hands. Nothing but this constant
/// decides it: a sheet is read as `ORDER` in reading order, and the
/// only thing that would break by changing it is every existing font
/// file.
pub const SHEET_COLUMNS: usize = 16;

/// The missing-glyph box: a hollow rectangle the size of a capital, so a
/// hole in the font is visible rather than silently swallowed.
///
/// Deliberately *not* a cell of the sheet. It is what a character the
/// font has never heard of gets, and it has to exist even if the sheet
/// itself fails to decode -- which is the one case where drawing boxes
/// is exactly the right thing to do, because the alternative is a game
/// whose menus are blank.
pub const MISSING: Rows = {
    let mut rows = [0u16; CELL];
    let full = 0b1111_1111_1000_0000;
    let sides = 0b1000_0000_1000_0000;
    let mut row = ABOVE;
    while row < ABOVE + CAP_HEIGHT {
        rows[row] = if row == ABOVE || row == ABOVE + CAP_HEIGHT - 1 { full } else { sides };
        row += 1;
    }
    rows
};

/// A decoded font sheet: one entry per character of `ORDER`.
///
/// **A value the game holds, not a table this crate keeps.** The sheet is
/// the game's picture -- its letters are its art, under its licence -- so
/// the engine decodes what it is handed and remembers nothing: which file,
/// whether a copy on disk wins over one compiled in, and what to do when
/// neither decodes are the game's decisions (a game typically keeps one of
/// these for the life of the process, and asks it for a glyph whenever an
/// atlas is built or a picture painted).
///
/// An empty one ([`Font::boxes`]) draws every character as the
/// missing-glyph box -- which is a menu full of rectangles, and therefore
/// a bug report, rather than a menu full of nothing.
#[derive(Debug, Clone, Default)]
pub struct Font {
    rows: Vec<Rows>,
}

impl Font {
    /// The font a sheet draws, or why it is not one. See `decode_sheet`.
    pub fn decode(bytes: &[u8]) -> anyhow::Result<Font> {
        decode_sheet(bytes).map(|rows| Font { rows })
    }

    /// No sheet at all: every character the missing-glyph box.
    pub fn boxes() -> Font {
        Font::default()
    }

    /// Rows for one character, or the missing-glyph box.
    ///
    /// The character is found by walking `ORDER`, which is a hundred and
    /// eighty-six comparisons and looks like the wrong shape for a font
    /// lookup. It is not on any hot path: text is drawn from the texture
    /// atlas, which asks this once per glyph while it is being built, and
    /// the only other callers are the offscreen snapshotters and the tests.
    /// A second table mapping character to index would be a second thing
    /// that can disagree with `ORDER`, which is the failure this file has
    /// been paying for elsewhere.
    pub fn glyph(&self, c: char) -> Rows {
        let Some(index) = ORDER.chars().position(|g| g == c) else {
            return MISSING;
        };
        self.rows.get(index).copied().unwrap_or(MISSING)
    }
}

/// Whether the pixel at `row`, `column` (0 = top left of the cell) of a
/// glyph is ink. What every rasteriser of the font -- the atlas, the
/// snapshot, the editor -- reads a glyph through, so none of them carries
/// its own copy of which bit is the left one.
#[inline]
pub fn lit(rows: &Rows, row: usize, column: usize) -> bool {
    row < CELL && column < CELL && rows[row] & (1 << (CELL - 1 - column)) != 0
}

/// Width in font pixels of a rendered string.
pub fn text_width(text: &str) -> usize {
    text.chars().count() * (GLYPH_WIDTH + GLYPH_SPACING)
}

/// Turns a font sheet into one row of bits per character of `ORDER`.
///
/// Any texel that is not fully transparent is ink. Colour is ignored on
/// purpose: the game tints text itself, and a sheet drawn in black so
/// its author could see it must draw the same letters as one drawn in
/// white.
fn decode_sheet(bytes: &[u8]) -> anyhow::Result<Vec<Rows>> {
    let image = image::load_from_memory(bytes)?.to_rgba8();
    let wanted = ORDER.chars().count();
    let rows = wanted.div_ceil(SHEET_COLUMNS);
    anyhow::ensure!(
        image.width() as usize == SHEET_COLUMNS * CELL && image.height() as usize >= rows * CELL,
        "a font sheet is {} by at least {} pixels ({SHEET_COLUMNS} cells of \
         {CELL}x{CELL} across, {wanted} of them); this one is {}x{}",
        SHEET_COLUMNS * CELL,
        rows * CELL,
        image.width(),
        image.height(),
    );
    Ok((0..wanted)
        .map(|index| {
            let origin_x = (index % SHEET_COLUMNS) * CELL;
            let origin_y = (index / SHEET_COLUMNS) * CELL;
            let mut glyph = [0u16; CELL];
            for (row, bits) in glyph.iter_mut().enumerate() {
                for column in 0..CELL {
                    let texel = image.get_pixel((origin_x + column) as u32, (origin_y + row) as u32);
                    if texel.0[3] != 0 {
                        // The top bit is the leftmost pixel, which is the
                        // way every reader of this table walks a row.
                        *bits |= 1 << (CELL - 1 - column);
                    }
                }
            }
            glyph
        })
        .collect())
}

/// Where the font lives in the texture array, and where in a layer each
/// glyph sits.
///
/// ## Why a glyph is not a layer any more
///
/// It was, and that was the point of the whole arrangement: one glyph
/// per array layer makes a character one textured quad instead of the
/// dozen a per-pixel renderer needs. What it cost was **179 layers**,
/// one per entry in `ORDER` -- against an array that wgpu's default
/// limits cap at 256. 1.5 added twenty-odd block textures, the array
/// came to 260, and the game refused to create it at all.
///
/// That cap turned out to be wgpu's portability floor rather than the
/// card's answer -- the card offers 2048, and the game now asks for it
/// (the renderer asks the adapter). The packing stays regardless: it is
/// what makes a font cost fifteen layers instead of a hundred and
/// seventy-nine, and layers spent on glyphs are layers not spent on the
/// world.
///
/// So the glyphs are *packed*: as many per layer as the resolution has
/// room for, laid out in a grid, and this carries where each one landed.
/// Nothing about the drawing changes except that a glyph quad starts at
/// an offset rather than at the corner.
///
/// **Since the font went to sixteen by sixteen** ([`CELL`]) a glyph's
/// quad is ten texels by sixteen, and its cell eleven by seventeen with
/// the gap: two to a layer at the pack's 32x32, so the 186 glyphs cost 93
/// layers where the six-by-nine face cost 16. The display face that went
/// with it (a second hand for titles, 93 layers of its own) is gone, so
/// the font as a whole is sixteen layers *cheaper* than it was. At a
/// 16x16 pack a glyph has a layer to itself.
///
/// The cells are strided rather than packed edge to edge, which leaves a
/// gap of empty texels between neighbours. That is not tidiness: the
/// interface reads a glyph four times a pixel (its shader), and the
/// tap a quarter of a pixel past a quad's edge lands in the gap rather
/// than in the next letter. See [`CELL_WIDTH`].
///
/// `Copy` and small, so it is passed by value to everything that draws
/// text rather than reached for through the renderer.
#[derive(Debug, Clone, Copy)]
pub struct FontAtlas {
    /// Where the glyphs start in the texture array.
    ///
    /// A field rather than the constant it was, because the font moved
    /// to the **end** of the array in 1.5 and the end is not a fixed
    /// place -- it is one past however many block images the pack turned
    /// out to have.
    pub base: u32,
    /// Fraction of the layer one glyph covers: `6/resolution` by
    /// `9/resolution` at the stock size. Measured from wherever the
    /// glyph's cell starts -- see `place`.
    pub u_max: f32,
    pub v_max: f32,
    /// How many glyphs share a layer, and how many of them across.
    per_layer: u32,
    columns: u32,
    /// The size of one cell as a fraction of the layer, which is the
    /// step from one glyph's corner to the next one's.
    stride_u: f32,
    stride_v: f32,
}

impl FontAtlas {
    /// A font atlas for a stated resolution, with the glyphs where
    /// `load` would have put them.
    ///
    /// For the tests, and for the screen snapshotter -- see the
    /// `ui_snapshot` example, which draws the interface into a PNG so it
    /// can be *looked at* without a graphics card. An interface nobody
    /// can see is an interface nobody can review.
    ///
    /// **And for the atlas itself**, which lays the glyphs out by
    /// [`FontAtlas::grid`] and then describes them with this -- one
    /// function for both, so the table that says where a glyph is cannot
    /// disagree with the sheet that put it there.
    pub fn for_size(resolution: u32, base: u32) -> Self {
        let (columns, rows) = Self::grid(resolution);
        let per_layer = (columns * rows).max(1);
        Self {
            base,
            u_max: GLYPH_WIDTH as f32 / resolution as f32,
            v_max: CELL as f32 / resolution as f32,
            per_layer,
            columns,
            // The *cell*, not the glyph and not the layer divided by the
            // count: the gap between ink and cell is what keeps a glyph
            // out of its neighbour at every mip level below the first,
            // and dividing the layer instead put the two readings of this
            // table a texel apart at every resolution but sixteen. See
            // `CELL_WIDTH`.
            stride_u: CELL_WIDTH as f32 / resolution as f32,
            stride_v: CELL_HEIGHT as f32 / resolution as f32,
        }
    }

    /// How the glyphs are laid out at a given texture resolution.
    ///
    /// Answers `(columns, rows)`, at least one of each: a pack whose
    /// tiles are smaller than a glyph gets one glyph per layer and a
    /// clipped one, which is what it asked for.
    pub fn grid(resolution: u32) -> (u32, u32) {
        (
            (resolution / CELL_WIDTH as u32).max(1),
            (resolution / CELL_HEIGHT as u32).max(1),
        )
    }

    /// The layer holding a character, and where in it the glyph starts.
    ///
    /// Layer 0 with no offset for anything outside `ORDER`, which draws
    /// the same visible box a missing glyph would.
    #[inline]
    pub fn place(&self, c: char) -> (u32, f32, f32) {
        let Some(index) = ORDER.chars().position(|g| g == c) else {
            return (0, 0.0, 0.0);
        };
        let index = index as u32;
        let slot = index % self.per_layer;
        (
            self.base + index / self.per_layer,
            (slot % self.columns) as f32 * self.stride_u,
            (slot / self.columns) as f32 * self.stride_v,
        )
    }

    /// A stand-in for tests, which lay text out without a GPU.
    ///
    /// One glyph per layer and a whole layer each, so a test that maps a
    /// quad back to the character it stands for can do it by layer alone
    /// -- see the game's own layout dumps.
    pub fn for_test() -> Self {
        Self {
            base: 1,
            u_max: 1.0,
            v_max: 1.0,
            per_layer: 1,
            columns: 1,
            stride_u: 1.0,
            stride_v: 1.0,
        }
    }
}
