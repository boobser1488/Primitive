//! Any interface screen, built by its own code and painted without a
//! graphics card -- for `ui::snapshot`.
//!
//! ## Why this is not inside `snapshot`
//!
//! The snapshot harness is `#[cfg(test)]`: it was a tool run from a test
//! binary, and nothing outside a test could reach its rasteriser. The
//! interface editor is a program, and it has to show a screen *exactly*
//! as the game draws it -- the same `Menu::build_into`, the same
//! `InventoryScreen::build`, the same skin pictures and font. So the two
//! things the editor needs from the harness live here, outside the test
//! gate, and the harness paints through them:
//!
//! * [`Canvas`] -- the quads-to-pixels rasteriser, in linear light, the
//!   way the card blends into an sRGB target (see `snapshot::ground`).
//! * [`Shot`] / [`build`] -- each screen the editor offers, built by the
//!   screen's own code with the elements it placed recorded
//!   (`style::while_recording_places`).
//!
//! Rejected: a copy of the rasteriser in the editor crate. The harness's
//! pictures are held to the real pipeline by
//! `the_snapshot_paints_what_the_real_pipeline_paints`; a second copy
//! would be held to nothing, and an editor whose picture drifted from the
//! game's would be moving buttons on a screen nobody plays.

use crate::engine::font::{glyph, lit, CELL, GLYPH_WIDTH};
use crate::engine::texture::{FaceLayers, FontAtlas, GLYPHS};
use crate::ui::hotbar::{HotbarVertex, UNTEXTURED};
use crate::ui::lang::Language;
use crate::ui::style::Placed;
use crate::ui::widgets::{Layout, Rect};

/// One pixel: linear light, alpha carried and ignored.
pub type Pixel = [f32; 4];

/// The sRGB transfer curve, byte in, linear light out.
pub fn from_srgb(byte: u8) -> f32 {
    let c = byte as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A picture being painted, in linear light.
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Pixel>,
}

impl Canvas {
    /// A canvas of one flat colour, named in sRGB bytes.
    pub fn flat(width: u32, height: u32, grey: [u8; 3]) -> Self {
        let colour = [from_srgb(grey[0]), from_srgb(grey[1]), from_srgb(grey[2]), 1.0];
        Self { width, height, pixels: vec![colour; (width * height) as usize] }
    }

    fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }

    /// Interface space to pixels: x in [-aspect, aspect], y up in [-1, 1].
    pub fn to_pixel(&self, (x, y): (f32, f32)) -> (f32, f32) {
        ((x / self.aspect() + 1.0) * 0.5 * self.width as f32, (1.0 - (y + 1.0) * 0.5) * self.height as f32)
    }

    /// Turns the quads into pixels.
    ///
    /// Two triangles a quad, and nearly every quad is axis-aligned, so
    /// this fills rectangles: the corners of each six-vertex run are its
    /// bounds. Text comes off the game's own bitmap font, the skin off the
    /// pictures compiled into the binary; a block icon is a flat plate,
    /// because a block's texture lives on the card.
    pub fn paint(&mut self, vertices: &[HotbarVertex], font: FontAtlas) {
        let glyphs = glyph_lookup(font);
        let skin = crate::ui::widgets::skin();
        for quad in vertices.chunks_exact(6) {
            let xs = quad.iter().map(|v| v.position[0]);
            let ys = quad.iter().map(|v| v.position[1]);
            let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
            let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
            let tint = quad[0].tint;

            // **Two triangles that are not a box.** The map's arrows are
            // triangles (`map_screen::arrow`), and filled as their bounds
            // they came out as black squares.
            //
            // **Or a box whose corners differ in colour.** The globes of
            // `ui::orbit` other than the pixel one are meshes with a colour
            // at every corner, which `hotbar.wgsl` blends across each
            // triangle; filled flat from the first corner they came out
            // here as the very pixels they were made to replace.
            let blended = quad.iter().any(|v| v.tint != tint);
            if quad[0].tex_layer == UNTEXTURED && (blended || !is_a_box(quad, (x0, y0, x1, y1))) {
                for triangle in quad.chunks_exact(3) {
                    self.fill_triangle(
                        [
                            (triangle[0].position[0], triangle[0].position[1]),
                            (triangle[1].position[0], triangle[1].position[1]),
                            (triangle[2].position[0], triangle[2].position[1]),
                        ],
                        [triangle[0].tint, triangle[1].tint, triangle[2].tint],
                    );
                }
                continue;
            }

            let layer = quad[0].tex_layer;
            if layer != UNTEXTURED && layer >= crate::ui::map_sketch::MAP_BASE {
                let us = quad.iter().map(|v| v.uv[0]);
                let vs = quad.iter().map(|v| v.uv[1]);
                let (u0, u1) = (us.clone().fold(f32::MAX, f32::min), us.fold(f32::MIN, f32::max));
                let (v0, v1) = (vs.clone().fold(f32::MAX, f32::min), vs.fold(f32::MIN, f32::max));
                let layer = layer - crate::ui::map_sketch::MAP_BASE;
                crate::ui::map_sketch::held_for_pictures::with_layer(layer, |picture| {
                    self.fill_filtered(picture, (x0, y0, x1, y1), (u0, v0, u1, v1), tint, layer == crate::ui::map_sketch::PAPER_LAYER);
                });
                continue;
            }

            if let Some(piece) = skin.piece_of(quad[0].tex_layer) {
                let us = quad.iter().map(|v| v.uv[0]);
                let vs = quad.iter().map(|v| v.uv[1]);
                let (u0, u1) = (us.clone().fold(f32::MAX, f32::min), us.fold(f32::MIN, f32::max));
                let (v0, v1) = (vs.clone().fold(f32::MAX, f32::min), vs.fold(f32::MIN, f32::max));
                self.fill_picture(skin_picture(piece), (x0, y0, x1, y1), (u0, v0, u1, v1), tint);
                continue;
            }

            match quad[0].tex_layer {
                UNTEXTURED => self.fill(x0, y0, x1, y1, tint),
                // A glyph quad's corner is its *smallest* uv, whichever
                // corner comes first -- see `FontAtlas::place`.
                layer => match glyphs.get(&(
                    layer,
                    key(quad.iter().map(|v| v.uv[0]).fold(f32::MAX, f32::min)),
                    key(quad.iter().map(|v| v.uv[1]).fold(f32::MAX, f32::min)),
                )) {
                    Some(&c) => self.draw_glyph(c, x0, y0, x1, y1, tint),
                    // A block icon: a plate through its own tint, so a
                    // garment comes out its garment's colour and an empty
                    // square's ghost comes out faint (see the history in
                    // `snapshot`).
                    None => {
                        let plate = [0.36 * tint[0], 0.44 * tint[1], 0.52 * tint[2], tint[3]];
                        let lip = [0.5 * tint[0], 0.6 * tint[1], 0.7 * tint[2], tint[3]];
                        self.fill(x0, y0, x1, y1, plate);
                        self.fill(x0, y0, x1, y0 + 0.004, lip);
                    }
                },
            }
        }
    }

    /// One glyph over its quad, **the way `hotbar.wgsl` draws it**: four
    /// samples a pixel, a quarter of a pixel either side of its centre,
    /// each reading the nearest font pixel, and the share of them that
    /// land on ink is how much of the tint the pixel takes.
    ///
    /// It used to fill each font pixel as a rectangle rounded to whole
    /// screen pixels, which was the truth while a font pixel was always
    /// more than a screen pixel. Since the font went to sixteen by sixteen
    /// it is not, at the note size on a 720-line window -- and a rounded
    /// rectangle less than a pixel wide is either a whole pixel or none,
    /// so this harness showed letters with strokes missing that the game
    /// draws grey. A picture of the interface that disagrees with the
    /// interface about whether a letter can be read is worse than none.
    fn draw_glyph(&mut self, c: char, x0: f32, y0: f32, x1: f32, y1: f32, tint: [f32; 4]) {
        let rows = glyph(c);
        let (left, top) = self.to_pixel((x0, y1));
        let (right, bottom) = self.to_pixel((x1, y0));
        let (across, down) = ((right - left).max(1e-3), (bottom - top).max(1e-3));
        let (w, h) = (self.width as i32, self.height as i32);
        let (px0, px1) = ((left.floor() as i32).max(0), (right.ceil() as i32).min(w));
        let (py0, py1) = ((top.floor() as i32).max(0), (bottom.ceil() as i32).min(h));
        let alpha = tint[3].clamp(0.0, 1.0);
        for y in py0..py1 {
            for x in px0..px1 {
                // The card only shades a pixel whose centre is inside the
                // quad, and so does this.
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                if cx < left || cx >= right || cy < top || cy >= bottom {
                    continue;
                }
                let mut ink = 0u32;
                for (ox, oy) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                    let column = ((cx + ox - left) / across * GLYPH_WIDTH as f32).floor();
                    let row = ((cy + oy - top) / down * CELL as f32).floor();
                    if column >= 0.0 && row >= 0.0 && lit(&rows, row as usize, column as usize) && (column as usize) < GLYPH_WIDTH {
                        ink += 1;
                    }
                }
                if ink == 0 {
                    continue;
                }
                let a = alpha * ink as f32 / 4.0;
                let at = (y * w + x) as usize;
                let under = self.pixels[at];
                for channel in 0..3 {
                    let over = tint[channel].clamp(0.0, 1.0);
                    self.pixels[at][channel] = under[channel] * (1.0 - a) + over * a;
                }
            }
        }
    }

    /// Fills one rectangle in interface coordinates, blended by its alpha.
    pub fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, tint: [f32; 4]) {
        let (w, h) = (self.width as i32, self.height as i32);
        let (left, top) = self.to_pixel((x0, y1));
        let (right, bottom) = self.to_pixel((x1, y0));
        let (px0, px1) = ((left.round() as i32).max(0), (right.round() as i32).min(w));
        let (py0, py1) = ((top.round() as i32).max(0), (bottom.round() as i32).min(h));
        let alpha = tint[3].clamp(0.0, 1.0);
        for y in py0..py1 {
            for x in px0..px1 {
                let at = (y * w + x) as usize;
                let under = self.pixels[at];
                for channel in 0..3 {
                    // Linear in, linear stored: the blend the card does
                    // into an sRGB target.
                    let over = tint[channel].clamp(0.0, 1.0);
                    self.pixels[at][channel] = under[channel] * (1.0 - alpha) + over * alpha;
                }
            }
        }
    }

    /// Fills one triangle, whichever way it is wound, its colour blended
    /// between its corners' as the card blends the tint.
    fn fill_triangle(&mut self, points: [(f32, f32); 3], tints: [[f32; 4]; 3]) {
        let p = points.map(|q| self.to_pixel(q));
        let area = edge(p[0], p[1], p[2]);
        if area.abs() < 1e-6 {
            return;
        }
        let (w, h) = (self.width as i64, self.height as i64);
        let min_x = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor().max(0.0) as i64;
        let max_x = (p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil() as i64).clamp(0, w);
        let min_y = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor().max(0.0) as i64;
        let max_y = (p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil() as i64).clamp(0, h);
        for y in min_y..max_y {
            for x in min_x..max_x {
                let at = (x as f32 + 0.5, y as f32 + 0.5);
                let weights = [edge(p[1], p[2], at) / area, edge(p[2], p[0], at) / area, edge(p[0], p[1], at) / area];
                if weights.iter().any(|&e| e < 0.0) {
                    continue;
                }
                let tint: [f32; 4] =
                    std::array::from_fn(|k| weights[0] * tints[0][k] + weights[1] * tints[1][k] + weights[2] * tints[2][k]);
                let alpha = tint[3].clamp(0.0, 1.0);
                let index = (y * w + x) as usize;
                let under = self.pixels[index];
                for channel in 0..3 {
                    let over = tint[channel].clamp(0.0, 1.0);
                    self.pixels[index][channel] = under[channel] * (1.0 - alpha) + over * alpha;
                }
            }
        }
    }

    /// A layer of the map's array, sampled between texels the way its two
    /// samplers do (`engine::map_paper`): repeating for the paper, held
    /// at the edge for a tile or a mark. Decoded out of sRGB first and
    /// blended by its straight alpha, as the card does.
    fn fill_filtered(
        &mut self,
        picture: &image::RgbaImage,
        (x0, y0, x1, y1): (f32, f32, f32, f32),
        (u0, v0, u1, v1): (f32, f32, f32, f32),
        tint: [f32; 4],
        repeat: bool,
    ) {
        let (cw, ch) = (self.width as i32, self.height as i32);
        let (left, top) = self.to_pixel((x0, y1));
        let (right, bottom) = self.to_pixel((x1, y0));
        let (px0, px1) = ((left.round() as i32).max(0), (right.round() as i32).min(cw));
        let (py0, py1) = ((top.round() as i32).max(0), (bottom.round() as i32).min(ch));
        if px1 <= px0 || py1 <= py0 {
            return;
        }
        let (w, h) = (picture.width() as i32, picture.height() as i32);
        let texel = |x: i32, y: i32| -> [f32; 4] {
            let (x, y) = if repeat { (x.rem_euclid(w), y.rem_euclid(h)) } else { (x.clamp(0, w - 1), y.clamp(0, h - 1)) };
            let p = picture.get_pixel(x as u32, y as u32).0;
            [from_srgb(p[0]), from_srgb(p[1]), from_srgb(p[2]), f32::from(p[3]) / 255.0]
        };
        let (across, down) = ((right - left).max(1e-3), (bottom - top).max(1e-3));
        for y in py0..py1 {
            let v = v0 + (v1 - v0) * ((y as f32 + 0.5 - top) / down);
            let fy = v * h as f32 - 0.5;
            let (ty, sy) = (fy - fy.floor(), fy.floor() as i32);
            for x in px0..px1 {
                let u = u0 + (u1 - u0) * ((x as f32 + 0.5 - left) / across);
                let fx = u * w as f32 - 0.5;
                let (tx, sx) = (fx - fx.floor(), fx.floor() as i32);
                let (a, b, c, d) = (texel(sx, sy), texel(sx + 1, sy), texel(sx, sy + 1), texel(sx + 1, sy + 1));
                let mut s = [0.0f32; 4];
                for k in 0..4 {
                    s[k] = (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty;
                }
                let alpha = s[3] * tint[3].clamp(0.0, 1.0);
                if alpha <= 0.0 {
                    continue;
                }
                let at = (y * cw + x) as usize;
                let under = self.pixels[at];
                for k in 0..3 {
                    let over = (s[k] * tint[k]).clamp(0.0, 1.0);
                    self.pixels[at][k] = under[k] * (1.0 - alpha) + over * alpha;
                }
            }
        }
    }

    /// A piece of the skin, sampled nearest the way `build_ui_sampler`
    /// does, decoded out of sRGB the way an `Rgba8UnormSrgb` fetch is,
    /// and multiplied by the tint exactly as `hotbar.wgsl` does.
    fn fill_picture(
        &mut self,
        picture: &image::RgbaImage,
        (x0, y0, x1, y1): (f32, f32, f32, f32),
        (u0, v0, u1, v1): (f32, f32, f32, f32),
        tint: [f32; 4],
    ) {
        let (cw, ch) = (self.width as i32, self.height as i32);
        let (l, t) = self.to_pixel((x0, y1));
        let (r, b) = self.to_pixel((x1, y0));
        let (left, right, top, bottom) = (l.round() as i32, r.round() as i32, t.round() as i32, b.round() as i32);
        let (px0, px1) = (left.max(0), right.min(cw));
        let (py0, py1) = (top.max(0), bottom.min(ch));
        if px1 <= px0 || py1 <= py0 {
            return;
        }
        let (w, h) = (picture.width().max(1), picture.height().max(1));
        let (across, down) = (((right - left) as f32).max(1.0), ((bottom - top) as f32).max(1.0));
        for y in py0..py1 {
            // Measured at the pixel's middle, which is what stops the last
            // row of one tile coming out of the next tile.
            let share = (y as f32 + 0.5 - top as f32) / down;
            let sy = (((v0 + (v1 - v0) * share) * h as f32) as i64).clamp(0, h as i64 - 1) as u32;
            for x in px0..px1 {
                let share = (x as f32 + 0.5 - left as f32) / across;
                let sx = (((u0 + (u1 - u0) * share) * w as f32) as i64).clamp(0, w as i64 - 1) as u32;
                let texel = picture.get_pixel(sx, sy).0;
                let alpha = (texel[3] as f32 / 255.0) * tint[3].clamp(0.0, 1.0);
                if alpha <= 0.0 {
                    continue;
                }
                let at = (y * cw + x) as usize;
                let under = self.pixels[at];
                for channel in 0..3 {
                    let over = (from_srgb(texel[channel]) * tint[channel]).clamp(0.0, 1.0);
                    self.pixels[at][channel] = under[channel] * (1.0 - alpha) + over * alpha;
                }
            }
        }
    }
}

/// Whether six vertices are the corners of the box they span.
fn is_a_box(quad: &[HotbarVertex], (x0, y0, x1, y1): (f32, f32, f32, f32)) -> bool {
    let on = |v: f32, a: f32, b: f32| (v - a).abs() < 1e-5 || (v - b).abs() < 1e-5;
    quad.iter().all(|v| on(v.position[0], x0, x1) && on(v.position[1], y0, y1))
}

pub fn edge(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// Which character each (layer, u, v) is, so text can be drawn back.
fn glyph_lookup(font: FontAtlas) -> std::collections::HashMap<(u32, i32, i32), char> {
    GLYPHS
        .chars()
        .map(|c| {
            let (layer, u, v) = font.place(c);
            ((layer, key(u), key(v)), c)
        })
        .collect()
}

/// UVs come back through a float; a rounded key compares them safely.
fn key(v: f32) -> i32 {
    (v * 10_000.0).round() as i32
}

/// One of the interface's own pictures, decoded once for the process,
/// off the copy compiled into the binary (`embedded::TEXTURES`) -- the
/// same copy the atlas is built from.
pub fn skin_picture(piece: crate::ui::widgets::Piece) -> &'static image::RgbaImage {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<&'static str, &'static image::RgbaImage>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().expect("the skin cache");
    cache.entry(piece.file()).or_insert_with(|| {
        let bytes = crate::embedded::texture(piece.file()).expect("the skin is compiled in");
        let image = image::load_from_memory(bytes).expect("a skin picture").to_rgba8();
        // Leaked: fifteen pictures of a few kilobytes, against handing
        // out a reference into a lock held for as long as a caller draws.
        let leaked: &'static image::RgbaImage = Box::leak(Box::new(image));
        leaked
    })
}

/// The layer numbers the editor draws with: the fixture atlas's, which
/// put the skin where `skin_picture` can find it by layer.
pub fn layers() -> FaceLayers {
    FaceLayers::empty_for_test()
}

/// The font the editor and the style audit draw with.
pub fn font() -> FontAtlas {
    FontAtlas::for_size(32, 1_000)
}

// ------------------------------------------------------------------ screens

/// A screen the editor can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shot {
    Main,
    Worlds,
    NewWorld,
    /// The first launch's name screen.
    ChooseName,
    Settings,
    /// A page of the settings other than the first. Each is its own entry
    /// because the elements of a page exist only while it is on screen: a
    /// row on GRAPHICS is never placed while GAME is showing, and an
    /// element that is never placed is one the editor cannot select.
    SettingsPage(crate::ui::menu::SettingsTab),
    Controls,
    TouchLayout,
    Orbit,
    Pause,
    Servers,
    ServerForm,
    ServerWindow,
    Connecting,
    Credits,
    Inventory,
    Chest,
    Station,
    Chat,
    Death,
    /// The belt and the gauges' panel over the world, the way the frame
    /// draws them -- the panel is `hud.gauges`, and dragging it moves the
    /// meters (`hud::gauge_panel`).
    Hud,
    // ---- states, not screens ----
    //
    // Each of these is a screen above in the state a player finds it in
    // after some play, rather than on a first launch: a list with a name
    // too long for it, a page of the pack other than the first, the book
    // open. They are here because the overflow sweep
    // (`ui::overflow_tests`) and the before-and-after sheets walk this
    // list, and a screen in a state nobody built is a screen nobody
    // checked -- the owner's "text runs into the elements" was found in
    // exactly those states.
    /// The world list with four worlds in it, one of them named longer
    /// than any row is wide.
    WorldsFull,
    /// The server list with three servers, one with a long name and a
    /// long address.
    ServersFull,
    /// Renaming the first of those worlds.
    RenameWorld,
    /// "Delete this world?", naming the long one.
    Confirm,
    /// A connection that failed, with a reason a sentence long.
    Failed,
    /// The pack full: every square taken, three-digit counts, the
    /// longest names, and so the recipes it makes listed beside it.
    PackFull,
    /// The pack's other three pages.
    PackHealth,
    PackBackpack,
    PackLearn,
    /// The book: recipes, the map, and the operator's give page.
    JournalRecipes,
    JournalMap,
    JournalGive,
    /// Down and bleeding out, and falling asleep.
    Downed,
    Sleep,
}

impl Shot {
    pub const ALL: &'static [Shot] = &[
        Shot::Main,
        Shot::Worlds,
        Shot::NewWorld,
        Shot::ChooseName,
        Shot::Settings,
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Graphics),
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Light),
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Detail),
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Sound),
        Shot::SettingsPage(crate::ui::menu::SettingsTab::Controls),
        Shot::Controls,
        Shot::TouchLayout,
        Shot::Orbit,
        Shot::Pause,
        Shot::Servers,
        Shot::ServerForm,
        Shot::ServerWindow,
        Shot::Connecting,
        // Not in the unbranded build's editor: the screen is the authors'
        // names, and that build has none (`brand`).
        #[cfg(not(feature = "unbranded"))]
        Shot::Credits,
        Shot::Inventory,
        Shot::Chest,
        Shot::Station,
        Shot::Chat,
        Shot::Death,
        Shot::Hud,
        Shot::WorldsFull,
        Shot::ServersFull,
        Shot::RenameWorld,
        Shot::Confirm,
        Shot::Failed,
        Shot::PackFull,
        Shot::PackHealth,
        Shot::PackBackpack,
        Shot::PackLearn,
        Shot::JournalRecipes,
        Shot::JournalMap,
        Shot::JournalGive,
        Shot::Downed,
        Shot::Sleep,
    ];

    /// The screen's name in a file name: `<key>_<preset>_<language>.png`.
    /// ASCII and stable.
    pub fn key(self) -> &'static str {
        match self {
            Shot::Main => "main",
            Shot::Worlds => "worlds",
            Shot::NewWorld => "new_world",
            Shot::ChooseName => "choose_name",
            Shot::Settings => "settings",
            Shot::SettingsPage(tab) => match tab {
                crate::ui::menu::SettingsTab::Game => "settings",
                crate::ui::menu::SettingsTab::Graphics => "settings_graphics",
                crate::ui::menu::SettingsTab::Light => "settings_light",
                crate::ui::menu::SettingsTab::Detail => "settings_detail",
                crate::ui::menu::SettingsTab::Sound => "settings_sound",
                crate::ui::menu::SettingsTab::Controls => "settings_controls",
            },
            Shot::Controls => "controls",
            Shot::TouchLayout => "touch_layout",
            Shot::Orbit => "orbit",
            Shot::Pause => "pause",
            Shot::Servers => "servers",
            Shot::ServerForm => "server_form",
            Shot::ServerWindow => "server_window",
            Shot::Connecting => "connecting",
            Shot::Credits => "credits",
            Shot::Inventory => "inventory",
            Shot::Chest => "chest",
            Shot::Station => "station",
            Shot::Chat => "chat",
            Shot::Death => "death",
            Shot::Hud => "hud",
            Shot::WorldsFull => "worlds_full",
            Shot::ServersFull => "servers_full",
            Shot::RenameWorld => "rename_world",
            Shot::Confirm => "confirm",
            Shot::Failed => "failed",
            Shot::PackFull => "pack_full",
            Shot::PackHealth => "pack_health",
            Shot::PackBackpack => "pack_backpack",
            Shot::PackLearn => "pack_learn",
            Shot::JournalRecipes => "journal_recipes",
            Shot::JournalMap => "journal_map",
            Shot::JournalGive => "journal_give",
            Shot::Downed => "downed",
            Shot::Sleep => "sleep",
        }
    }
}

/// What the editor shows: the quads the screen drew, already grown the
/// way the frame loop grows it, and every element it placed, in the same
/// space as the quads.
pub struct Built {
    pub vertices: Vec<HotbarVertex>,
    pub places: Vec<Placed>,
    /// How much the frame loop multiplied the screen by about the middle
    /// of the window. A drag of `d` on the screen is `d / grow` in the
    /// sheet's units.
    pub grow: f32,
}

thread_local! {
    static NO_SCENE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Builds the rest of `body` with the menu's backdrop switched off in the
/// settings, which is what puts the main menu in the middle of the glass
/// rather than at the left beside a scene (`menu::MenuColumn::centred`).
/// For the layout sheets, which picture both.
pub fn without_scene<T>(body: impl FnOnce() -> T) -> T {
    let before = NO_SCENE.with(|cell| cell.replace(true));
    let answer = body();
    NO_SCENE.with(|cell| cell.set(before));
    answer
}

/// Builds `shot` the way the game does, at `width` x `height` with the
/// interface size `scale`, for a finger or a pointer.
pub fn build(shot: Shot, language: Language, width: u32, height: u32, scale: f32, touch: bool) -> Built {
    use crate::ui::menu::{Backdrop, Menu, MenuContext, Screen, ServerList};
    crate::ui::widgets::pretend_touch(Some(touch));
    let aspect = width as f32 / height as f32;
    let layout = Layout::for_screen(aspect, scale).with_touch(touch);
    crate::ui::inventory_screen::lay_out_for(layout);
    let font = font();
    let layers = layers();
    let settings = crate::settings::ClientSettings {
        language,
        menu_background: NO_SCENE.with(|cell| !cell.get()),
        ..Default::default()
    };
    let worlds = match shot {
        Shot::WorldsFull | Shot::RenameWorld => crate::logic::worlds::Worlds::load(some_worlds()),
        _ => crate::logic::worlds::Worlds::load(std::env::temp_dir().join("primitive-preview-no-such-folder")),
    };

    let mut grow = 1.0;
    // The HUD is grown in pieces about different points, as the frame
    // grows it, so it arrives here grown already. See `Shot::Hud`.
    let mut grown_already = false;
    let (vertices, places) = crate::ui::style::while_recording_places(|| {
        let menu_screen = match shot {
            Shot::Main => Some(Screen::Main),
            Shot::Worlds => Some(Screen::Worlds),
            Shot::NewWorld => Some(Screen::CreatingWorld),
            Shot::ChooseName => Some(Screen::ChoosingName),
            Shot::Settings | Shot::SettingsPage(_) => Some(Screen::Settings),
            Shot::Controls => Some(Screen::Controls),
            Shot::Orbit => Some(Screen::Orbit),
            Shot::Pause => Some(Screen::Paused),
            Shot::Servers => Some(Screen::Servers),
            Shot::ServerForm => Some(Screen::Editing(None)),
            Shot::Credits => Some(Screen::Credits),
            Shot::WorldsFull => Some(Screen::Worlds),
            Shot::ServersFull => Some(Screen::Servers),
            Shot::RenameWorld => Some(Screen::RenamingWorld(0)),
            Shot::Confirm => Some(Screen::Confirm {
                question: crate::ui::lang::Msg::Delete,
                detail: LONG_WORLD.to_string(),
                confirm_label: crate::ui::lang::Msg::Delete,
                action: Box::new(crate::ui::menu::Action::Back),
            }),
            Shot::Failed => Some(Screen::Failed {
                label: "a-rather-long-server-name.play.example.org:25565".to_string(),
                reason: "the server did not answer in time: the connection was refused by the remote host".to_string(),
            }),
            Shot::TouchLayout | Shot::ServerWindow | Shot::Connecting => Some(Screen::Main),
            _ => None,
        };
        if let Some(screen) = menu_screen {
            let servers = if shot == Shot::ServersFull { some_servers() } else { ServerList::default() };
            let mut menu = Menu::new(servers);
            menu.set_screen_size(width, height);
            menu.screen = screen;
            match shot {
                Shot::TouchLayout => {
                    menu.begin_arranging(crate::settings::TouchLayout::default());
                    menu.screen = Screen::TouchControls;
                }
                Shot::Connecting => menu.begin_connecting("play.example.org".to_string()),
                Shot::ServerWindow => menu.receive_form(&a_server_window()),
                Shot::SettingsPage(tab) => menu.show_settings_tab(tab),
                _ => {}
            }
            let context = MenuContext {
                version: env!("CARGO_PKG_VERSION"),
                font,
                settings: &settings,
                worlds: &worlds,
                background: Backdrop::Bare,
                layout,
            };
            let mut vertices = Vec::new();
            menu.build_into(&context, &mut vertices);
            return vertices;
        }
        match shot {
            Shot::Inventory | Shot::PackFull | Shot::PackHealth | Shot::PackBackpack | Shot::PackLearn => {
                // **A map in it**, or the editor could never select MAP:
                // the pack offers it only to a player carrying one
                // (`inventory_screen::journal_button_rect`), and a button
                // that is never on the editor's picture is a button nobody
                // can move.
                let mut pack = if shot == Shot::PackFull { a_full_pack() } else { primitive_shared::inventory::Inventory::new() };
                pack.put_in_slot(9, primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_MAP, 1));
                let mut screen = crate::ui::inventory_screen::InventoryScreen::new();
                screen.open = true;
                screen.sync(&pack);
                screen.set_tab(match shot {
                    Shot::PackHealth => crate::ui::inventory_screen::Tab::Health,
                    Shot::PackBackpack => crate::ui::inventory_screen::Tab::Backpack,
                    Shot::PackLearn => crate::ui::inventory_screen::Tab::Learn,
                    _ => crate::ui::inventory_screen::Tab::Pack,
                });
                grow = crate::ui::inventory_screen::grow_by(layout);
                let mut v = Vec::new();
                screen.build_into(
                    font,
                    &layers,
                    &pack,
                    &primitive_shared::inventory::Equipment::new(),
                    &primitive_shared::injury::Injuries::default(),
                    &crate::ui::inventory_screen::Vitals::default(),
                    crate::ui::ladder_screen::Learning::nothing_yet(),
                    language,
                    &mut v,
                );
                v
            }
            Shot::Chest => {
                let pack = primitive_shared::inventory::Inventory::new();
                let mut chest = crate::ui::chest_screen::ChestScreen::new();
                chest.show(
                    (0, 0, 0),
                    primitive_shared::inventory::Inventory::chest(),
                    Some(primitive_shared::types::BLOCK_CHEST),
                    primitive_shared::protocol::ContainerKind::Chest,
                    None,
                    None,
                );
                grow = chest.grow_by(layout);
                let mut v = Vec::new();
                chest.build_into(font, &layers, &pack, language, &mut v);
                v
            }
            Shot::Station => {
                use primitive_shared::minigame::{tolerance, Game};
                let mut station = crate::ui::station_screen::StationScreen::new();
                station.asked_to_open();
                station.show(Game::Anvil, tolerance(None));
                let mut v = Vec::new();
                station.build_into(font, &layers, language, &mut v);
                grow = station.grow_by(layout);
                v
            }
            Shot::Hud => {
                grow = scale;
                grown_already = true;
                hud(font, aspect, scale)
            }
            Shot::JournalRecipes | Shot::JournalMap | Shot::JournalGive => {
                use crate::ui::journal::{Journal, Tab};
                let mut journal = Journal::new();
                journal.set_carries_map(true);
                journal.set_operator(true);
                journal.toggle(match shot {
                    Shot::JournalMap => Tab::Map,
                    Shot::JournalGive => Tab::Give,
                    _ => Tab::Recipes,
                });
                // A full pack and everything in it known, so the book has
                // a list down its left and a recipe open on its right --
                // an empty book is a picture of a placeholder line.
                let mut pack = a_full_pack();
                pack.put_in_slot(9, primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_MAP, 1));
                journal.set_discovered(primitive_shared::discovery::Discovered::from_kinds(
                    pack.slots().iter().flatten().map(|stack| stack.block),
                ));
                let player = crate::ui::map_screen::PlayerMark { x: 0.0, z: 0.0, yaw: 0.6, known: true };
                let mut v = Vec::new();
                journal.build_into(font, &layers, &pack, player, aspect, language, &mut v);
                v
            }
            Shot::Downed => {
                use primitive_shared::downed::{Cause, Down};
                let down = Down::new(Cause::Bleeding);
                let mut red = crate::ui::downed::Red::default();
                for _ in 0..200 {
                    red.step(down, false, 0.6, 0.05);
                }
                let mut v = Vec::new();
                crate::ui::downed::build_into(font, down, red, language, aspect, 1.0, &mut v);
                v
            }
            Shot::Sleep => {
                let mut sleep = crate::logic::posture::Sleep::default();
                sleep.set_asleep(true);
                sleep.tick(1.0);
                let mut v = Vec::new();
                crate::ui::sleep::build_into(font, &sleep, language, aspect, 1.0, &mut v);
                v
            }
            Shot::Chat => {
                let now = std::time::Instant::now();
                let mut chat = crate::ui::chat::Chat::new();
                chat.note("Ada joined the game", now);
                chat.said("Ada", false, "the copper is in the hills past the lake", now);
                chat.said("me", true, "on my way, bringing the flint", now);
                chat.open(now);
                for c in "hello".chars() {
                    chat.type_char(c);
                }
                let mut v = Vec::new();
                chat.build_into(font, aspect, touch, language, now, &mut v);
                v
            }
            _ => {
                let mut death = crate::ui::death::DeathScreen::new();
                death.open(crate::ui::names::death_cause("fell from a great height", language).into_owned());
                for _ in 0..40 {
                    death.tick(0.05);
                }
                grow = crate::ui::death::grow_by(layout);
                let mut v = Vec::new();
                death.build_into(font, language, &mut v);
                v
            }
        }
    });
    let mut vertices = vertices;
    // Grown the way the frame loop grows these screens before drawing
    // them, and the elements with them, so a rectangle here is where the
    // element is on the glass.
    let places = if grown_already {
        // The gauges' panel is the HUD's one element, and it grows about
        // the corner `gauge_panel` answers -- the same point its quads
        // were grown about.
        let (_, anchor) = crate::ui::hud::gauge_panel(aspect, touch);
        places
            .into_iter()
            .map(|p| Placed { at: p.at.map(|r| grown_about(r, anchor, grow)), base: grown_about(p.base, anchor, grow), ..p })
            .collect()
    } else {
        crate::ui::widgets::scale_about(&mut vertices, (0.0, 0.0), grow);
        places
            .into_iter()
            .map(|p| Placed { at: p.at.map(|r| grown(r, grow)), base: grown(p.base, grow), ..p })
            .collect()
    };
    crate::ui::widgets::pretend_touch(None);
    Built { vertices, places, grow }
}

fn grown(r: Rect, by: f32) -> Rect {
    Rect::new(r.x0 * by, r.y0 * by, r.x1 * by, r.y1 * by)
}

fn grown_about(r: Rect, (ax, ay): (f32, f32), by: f32) -> Rect {
    Rect::new(ax + (r.x0 - ax) * by, ay + (r.y0 - ay) * by, ax + (r.x1 - ax) * by, ay + (r.y1 - ay) * by)
}

/// The belt and the gauges, grown as `frame::interface` grows them.
///
/// **The belt is the pack's squares and not the game's pictures**: the
/// editor has no card to sample block pictures from, and what it is for is
/// where things stand. The gauges are the game's own (`hud::build_into`),
/// every one of them up, as a body in trouble shows them.
fn hud(font: FontAtlas, aspect: f32, scale: f32) -> Vec<HotbarVertex> {
    use crate::ui::hotbar::{BOTTOM, GAP, MAX_SLOTS, PAD, SELECTED_RING, SLOT, TOP};
    use crate::ui::widgets::Painter;
    let mut p = Painter::onto(font, Vec::new());
    let total = (SLOT + GAP) * MAX_SLOTS as f32 - GAP;
    let board = Rect::new(-total / 2.0 - PAD, BOTTOM - PAD, total / 2.0 + PAD, TOP);
    p.slab(board, crate::ui::hotbar::backdrop());
    for slot in 0..MAX_SLOTS {
        let centre = crate::ui::hotbar::slot_centre(slot, MAX_SLOTS);
        let cell = Rect::new(centre - SLOT / 2.0, BOTTOM, centre + SLOT / 2.0, BOTTOM + SLOT);
        p.cell(cell, p.theme().well);
        if slot == 0 {
            p.cell_ring(cell, SELECTED_RING);
        }
    }
    let mut v = p.into_vertices();
    let body = crate::ui::hud::BodyGauges {
        temperature_c: 33.0,
        comfort: primitive_shared::body::Comfort::of(33.0),
        hydration: 0.15,
        fatigue: 0.8,
        ..crate::ui::hud::BodyGauges::default()
    };
    let mut attention = crate::ui::hud::Attention::default();
    let gauges = crate::ui::hud::build_into(
        font,
        0.2,
        false,
        0.4,
        0.15,
        body,
        &primitive_shared::inventory::Inventory::new(),
        None,
        &mut attention,
        std::time::Instant::now(),
        aspect,
        &mut v,
    );
    let bottom = crate::ui::widgets::anchor::BOTTOM(aspect);
    crate::ui::widgets::scale_about(&mut v[..gauges.range.start], bottom, scale);
    crate::ui::widgets::scale_about(&mut v[gauges.range.clone()], gauges.anchor, gauges.growth(scale));
    v
}

/// The world list's longest name: longer than any row is wide on a phone,
/// in every language, so the row has to shorten it.
const LONG_WORLD: &str = "A very long name for one world by the river under the hills";

/// A saves folder with four worlds in it, made once a process.
///
/// On disk because that is the only way into `Worlds` -- the list is
/// what the folder holds -- and in the temporary folder under the
/// process's number, so two test binaries do not write into each
/// other's.
fn some_worlds() -> std::path::PathBuf {
    use primitive_shared::worldgen::{Preset, Zone};
    static ROOT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("primitive-preview-worlds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(&root);
        let mut worlds = crate::logic::worlds::Worlds::load(&root);
        for (name, seed) in [(LONG_WORLD, 42u32), ("Дом у реки", 1_209_552_189), ("Highland camp", 77), ("Fresh start", 5)] {
            let _ = worlds.create_in(name, seed, Preset::Normal, Zone::Temperate);
        }
        root
    })
    .clone()
}

/// A pack with every square taken: what an evening of play leaves, made
/// worse on purpose -- three-digit counts and the longest names, because
/// text only runs over things when there is text.
fn a_full_pack() -> primitive_shared::inventory::Inventory {
    use primitive_shared::inventory::{Inventory, Stack, SLOTS};
    use primitive_shared::types::*;
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::worn(BLOCK_STONE_PICKAXE, 1, 61));
    pack.put_in_slot(1, Stack::worn(BLOCK_STONE_AXE, 1, 12));
    pack.put_in_slot(5, Stack::new(BLOCK_BRICK_COURSES, 999));
    pack.put_in_slot(7, Stack::new(BLOCK_PEGGED_BIRCH_PLANKS, 640));
    let filler = [BLOCK_COBBLESTONE, BLOCK_LOG, BLOCK_PLANKS, BLOCK_COAL, BLOCK_CLAY, BLOCK_FLINT, BLOCK_STICK, BLOCK_COPPER_ORE, BLOCK_SAND];
    for slot in 0..SLOTS {
        if pack.slots()[slot].is_none() {
            pack.put_in_slot(slot, Stack::new(filler[slot % filler.len()], 100 + (slot as u32 * 37) % 800));
        }
    }
    pack
}

/// Three servers, one named and addressed longer than a row.
fn some_servers() -> crate::ui::menu::ServerList {
    use crate::ui::menu::{ServerEntry, ServerList};
    let entry = |name: &str, address: &str| ServerEntry { name: name.to_string(), address: address.to_string() };
    ServerList {
        servers: vec![
            entry("The very long name of a small server run by friends in the north", "a-rather-long-server-name.play.example.org:25565"),
            entry("Home", "192.168.1.20"),
            entry("Сервер у озера", "lake.example.org"),
        ],
    }
}

fn a_server_window() -> primitive_shared::protocol::ServerMessage {
    use primitive_shared::form::{FormElement, InputKind};
    primitive_shared::protocol::ServerMessage::OpenForm {
        id: "rules".into(),
        title: "Rules".into(),
        elements: vec![
            FormElement::Text("Be kind. No griefing near the plaza.".into()),
            FormElement::Input { label: "Name".into(), kind: InputKind::Plain, value: String::new(), max_chars: 16 },
            FormElement::Checkbox { label: "I agree".into(), checked: true },
            FormElement::Button { label: "Enter".into() },
        ],
    }
}

/// The screen painted, over the snapshot harness's flat ground.
pub fn paint(built: &Built, width: u32, height: u32) -> Canvas {
    let mut canvas = Canvas::flat(width, height, [70, 78, 92]);
    canvas.paint(&built.vertices, font());
    canvas
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
