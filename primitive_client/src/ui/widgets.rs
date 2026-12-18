//! The game's half of the interface's widgets.
//!
//! The widgets themselves -- `Painter`, `Layout`, `Rect`, `Theme`, the
//! type scale, the inks, every hit test and the inverse it is held to --
//! are Bad Engine's (`bad_engine_ui::widgets`), re-exported here whole so
//! that `widgets::Painter`, `widgets::Layout::for_screen` and
//! `widgets::size::body()` are the paths they always were. What stayed
//! is what only this game knows:
//!
//! * **Its pictures** ([`Piece`]): a stomach, a drop of water, a heart,
//!   the pack's four tab marks. The painter takes any [`Mark`]; which
//!   marks there are, and the order they sit in the texture array, is
//!   this list and `texture::EXTRA_TEXTURES`, held together by a test.
//! * **The one growth every centred screen shares** ([`screen_growth`]),
//!   measured against a chest -- a fact about this game's screens, not
//!   about laying a screen out.
//! * **A layout dump for a terminal** ([`dump_to_png`]), which reads the
//!   game's own font.
//!
//! Where the interface's pictures are and whether a finger is what
//! points at it are told to the engine once (`publish_skin` by the
//! texture loader, `publish_primary_hand` at startup), rather than read
//! out of the game by the widgets as they used to be.

pub use bad_engine_ui::widgets::*;

#[cfg(test)]
use crate::ui::hotbar::{HotbarVertex, UNTEXTURED};

/// One of the interface's own pictures.
///
/// The order is the lookup -- a piece's layer is the skin's first layer
/// plus its number (`Mark`) -- and it is the order of the `ui/` run at
/// the end of `texture::EXTRA_TEXTURES`. A piece inserted in the middle of either
/// list draws a heart where a tab's mark belongs, with nothing to say so,
/// so there is a test holding the two lists together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// Hunger's mark: a stomach. See `tools/textures/draw_vital_icons.py`.
    Stomach,
    /// Thirst's: a drop of water.
    Drop,
    /// Health's: a heart, on the body page beside the state of the body.
    Heart,
    /// The pack's four tabs: the body, the bundle of belongings, the
    /// rucksack and the path. See `inventory_screen::tab_mark`.
    TabBody,
    TabBundle,
    TabRucksack,
    TabPath,
    /// The other four meters' marks: a bolt, a pair of bubbles, a
    /// crescent moon and a thermometer -- pictures where the five-cell
    /// stamps were (`hud::PICTURE_STAMINA` and the rest).
    Stamina,
    Air,
    Rest,
    Warmth,
    BookLeft,
    BookRight,
    BookOpen,
}

impl Piece {
    /// Every piece, in the order the array holds them. Test-only: a
    /// widget names the one piece it draws; what needs the whole run is
    /// the check against `texture::EXTRA_TEXTURES` and the harness that
    /// turns a vertex list back into pixels without a card.
    #[cfg(test)]
    pub const ALL: [Piece; 14] = [
        Piece::Stomach,
        Piece::Drop,
        Piece::Heart,
        Piece::TabBody,
        Piece::TabBundle,
        Piece::TabRucksack,
        Piece::TabPath,
        Piece::Stamina,
        Piece::Air,
        Piece::Rest,
        Piece::Warmth,
        Piece::BookLeft,
        Piece::BookRight,
        Piece::BookOpen,
    ];

    /// The file it is drawn in, under `assets/textures/`.
    #[cfg(test)]
    pub fn file(self) -> &'static str {
        crate::engine::texture::EXTRA_TEXTURES[crate::engine::texture::EXTRA_UI_SKIN + self as usize]
    }
}

impl Mark for Piece {
    fn index(self) -> u32 {
        self as u32
    }
}

/// Which piece a layer is, if it is one of ours -- for the harnesses
/// that turn a vertex list back into pixels without a graphics card.
#[cfg(test)]
pub fn piece_of(skin: Skin, layer: u32) -> Option<Piece> {
    let index = skin.index_of(layer)? as usize;
    Piece::ALL.get(index).copied()
}

/// How much bigger than authored every centred screen is drawn: the pack,
/// a chest, a hearth, a station, the death notice.
///
/// **One number for all of them**, which is the whole of what it is for.
/// Each screen used to ask [`Layout::fit`] about its *own* shape, and the
/// answers differed by up to half: the pack is wide and low, so it had
/// room to spare where the chest, tall and narrow, had run out -- and the
/// pack's slots, its captions and its body text came out bigger than the
/// same slots and the same words one screen over. A player moves between
/// the pack and a chest a hundred times an hour; the squares have to be
/// the same squares.
///
/// The number is what fits the union of the pack and a chest -- the
/// widest and the tallest screen that is opened often -- so neither is
/// ever grown past the glass by it. A screen taller still (a body with
/// its rucksack tabs) takes [`Layout::no_more_than`] its own room, which
/// only ever makes it smaller than the rest, never larger.
///
/// Rejected: sizing everything to the *smallest* of the screens' own
/// answers across every kind. That is the corpse's rucksack page, opened
/// a few times a life, setting the size of the pack every other minute.
pub fn screen_growth(layout: Layout) -> f32 {
    layout.fit(screen_extent())
}

/// What [`screen_growth`] is measured against: a chest's extent.
///
/// **Not the pack's any more.** The pack is three columns under a row
/// of tabs now (`inventory_screen`, "the shape of the pack"), far wider
/// than any other screen, and measured here it drew every chest and
/// every station smaller to make room for columns they do not have. The
/// pack gives way on its own (`inventory_screen::grow_by`), and the
/// screens opened in the world share the chest's growth.
pub fn screen_extent() -> (f32, f32) {
    crate::ui::chest_screen::chest_extent()
}

/// Rasterises UI geometry into a PNG, for looking at a screen without
/// starting the game.
///
/// Test-only, and deliberately crude: it fills each quad's bounding box,
/// which is exact because every quad this UI emits is an axis-aligned
/// rectangle. Glyph quads are drawn as their actual 6x9 bitmaps -- text
/// as grey boxes would hide exactly the mistakes worth looking for
/// (labels overlapping, a number in the wrong corner) -- and block icons
/// come out as flat squares, since their textures need a GPU to load.
#[cfg(test)]
pub fn dump_to_png(vertices: &[HotbarVertex], width: u32, height: u32, path: &str) {
    use std::collections::HashMap;

    // Layer back to character, so glyph quads can be drawn as the
    // glyphs they stand for rather than as grey boxes.
    let font = crate::engine::texture::FontAtlas::for_test();
    let glyphs: HashMap<u32, char> = (0x21u8..=0x7e)
        .map(|b| (font.place(b as char).0, b as char))
        .collect();

    let aspect = width as f32 / height as f32;
    let to_pixels = |p: [f32; 2]| {
        (
            ((p[0] / aspect + 1.0) * 0.5 * width as f32).round() as i64,
            ((1.0 - p[1]) * 0.5 * height as f32).round() as i64,
        )
    };

    let skin = skin();
    let mut pixels = vec![[26u8, 30, 38]; (width * height) as usize];
    let mut blend = |x: i64, y: i64, colour: [f32; 4]| {
        if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
            return;
        }
        let index = (y as u32 * width + x as u32) as usize;
        let a = colour[3].clamp(0.0, 1.0);
        for channel in 0..3 {
            let over = colour[channel] * 255.0;
            let under = pixels[index][channel] as f32;
            pixels[index][channel] = (over * a + under * (1.0 - a)) as u8;
        }
    };

    for quad in vertices.chunks(6) {
        if quad.len() < 6 {
            break;
        }
        let (mut x0, mut y0) = (i64::MAX, i64::MAX);
        let (mut x1, mut y1) = (i64::MIN, i64::MIN);
        for v in quad {
            let (x, y) = to_pixels(v.position);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        let colour = quad[0].tint;
        // A mark (a heart, a tab's picture) comes out as a block of its
        // tint: this dump is for reading layouts in a terminal, and
        // `ui::snapshot` is the harness that draws the pictures.
        if piece_of(skin, quad[0].tex_layer).is_some() {
            for y in y0..y1 {
                for x in x0..x1 {
                    blend(x, y, colour);
                }
            }
            continue;
        }
        match glyphs.get(&quad[0].tex_layer) {
            Some(&c) => {
                let rows = crate::engine::font::glyph(c);
                let cell_w = (x1 - x0).max(1) as f32 / crate::engine::font::GLYPH_WIDTH as f32;
                let cell_h = (y1 - y0).max(1) as f32 / crate::engine::font::CELL as f32;
                for row in 0..crate::engine::font::CELL {
                    for column in 0..crate::engine::font::GLYPH_WIDTH {
                        if !crate::engine::font::lit(&rows, row, column) {
                            continue;
                        }
                        let px0 = x0 + (column as f32 * cell_w) as i64;
                        let py0 = y0 + (row as f32 * cell_h) as i64;
                        for y in py0..=(py0 + cell_h.ceil() as i64 - 1).max(py0) {
                            for x in px0..=(px0 + cell_w.ceil() as i64 - 1).max(px0) {
                                blend(x, y, colour);
                            }
                        }
                    }
                }
            }
            None => {
                let flat = quad[0].tex_layer == UNTEXTURED;
                // **The stand-in is tinted, because the shader tints.**
                // A block icon needs a GPU to load, so it comes out here
                // as a flat square standing for the picture -- and the
                // square used to be one fixed blue-grey whatever tint the
                // quad carried. That made every garment the same colour
                // as every stone (see `types::garment_tint`, which is how
                // twelve garments share four pictures), and it made the
                // faint ghost in an empty body square look like a solid
                // item lying in it: the one thing a picture of that
                // screen is taken to check.
                let fill = if flat {
                    colour
                } else {
                    [
                        0.40 * colour[0],
                        0.44 * colour[1],
                        0.52 * colour[2],
                        colour[3],
                    ]
                };
                for y in y0..y1 {
                    for x in x0..x1 {
                        blend(x, y, fill);
                    }
                }
            }
        }
    }

    let mut out = image::RgbImage::new(width, height);
    for (index, p) in pixels.iter().enumerate() {
        out.put_pixel(index as u32 % width, index as u32 / width, image::Rgb(*p));
    }
    out.save(path).expect("could not write the dump");
}

#[cfg(test)]
#[path = "widgets_tests.rs"]
mod tests;
