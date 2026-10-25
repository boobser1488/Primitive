//! The interface painted without a graphics card.
//!
//! ## Why this exists
//!
//! Every screen built on this crate is a pure function: it takes what it
//! shows and answers a list of coloured, textured quads. Nothing about
//! that needs a GPU -- the GPU is only what puts them on a monitor. So a
//! layout can be *looked at* from a terminal, and *hashed*: an interface
//! that can only be reviewed by launching the game is an interface that
//! gets reviewed once, and one that renders to a file in two seconds is
//! one anybody can put side by side with the last version and argue
//! about -- or hold to a golden picture, byte for byte.
//!
//! [`Canvas`] is the rasteriser: quads to pixels **in linear light**, the
//! way the card blends into an sRGB target, encoded to bytes once at the
//! end ([`to_srgb`]). A game holds its pictures to the real pipeline with
//! a test of its own that draws one screen both ways.
//!
//! ## What a game brings
//!
//! Its font's glyphs and its pictures, through [`Pictures`]: the sheet is
//! the game's art and this crate carries none, so it asks. A layer nobody
//! claims comes out a flat plate through its tint -- a block icon, whose
//! texture lives on the card.
//!
//! ## Why the canvas is linear light
//!
//! **A harness like this used to lie about every colour on every screen,
//! and the lie was one missing line.** The interface is drawn into an sRGB
//! surface, so the numbers a `Theme` holds are already linear light. The
//! card takes a panel's 0.144, blends in linear, and the surface
//! *encodes* on the way out: the pixel a player sees is 106. The harness
//! wrote `0.144 * 255` and saved 37 -- every panel, button and letter
//! roughly half as bright as the game draws it, so the pictures a layout
//! was argued from showed a different game.

use image::RgbaImage;

use crate::font::{lit, FontAtlas, Rows, CELL, GLYPH_WIDTH, ORDER};
use crate::{UiVertex, UNTEXTURED};

/// What the game knows that a picture of its interface needs.
pub trait Pictures {
    /// The rows of one of its font's glyphs. See `font::Font::glyph`.
    fn glyph(&self, c: char) -> Rows;

    /// If `layer` holds one of the game's own pictures, hands it to `draw`
    /// with the way the card samples it, and answers `true`; otherwise
    /// `false`, and the quad is a glyph or a plate.
    fn picture(&self, layer: u32, draw: &mut dyn FnMut(&RgbaImage, Sampling)) -> bool;
}

/// How the card reads a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sampling {
    /// The nearest texel: the interface's own marks, pixel art at any size.
    Nearest,
    /// Between texels, repeating past the edge or held at it.
    Smooth { repeat: bool },
}

/// Linear light back to the byte a PNG holds: the surface's own job in
/// the real frame, done once, at the end.
pub fn to_srgb(value: f32) -> u8 {
    let c = value.clamp(0.0, 1.0);
    let encoded = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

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
    /// bounds. Text comes off the game's own bitmap font and a picture off
    /// whatever the game says is on its layer ([`Pictures`]); anything
    /// else textured -- a block icon -- is a flat plate, because a
    /// block's texture lives on the card.
    pub fn paint(&mut self, vertices: &[UiVertex], font: FontAtlas, pictures: &dyn Pictures) {
        let glyphs = glyph_lookup(font);
        for quad in vertices.chunks_exact(6) {
            let xs = quad.iter().map(|v| v.position[0]);
            let ys = quad.iter().map(|v| v.position[1]);
            let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
            let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
            let tint = quad[0].tint;

            // **Two triangles that are not a box.** A map's arrows are
            // triangles, and filled as their bounds they came out as black
            // squares.
            //
            // **Or a box whose corners differ in colour.** A globe drawn
            // as a mesh has a colour at every corner, which the card blends
            // across each triangle; filled flat from the first corner it
            // came out here as the very pixels it was made to replace.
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

            // **The game's own pictures first** -- a map's tiles, the
            // interface's marks -- in whatever order it asks them, and only
            // then the font: a picture's layer is never a glyph's, and a
            // glyph's is asked of the font table below.
            let layer = quad[0].tex_layer;
            if layer != UNTEXTURED {
                let us = quad.iter().map(|v| v.uv[0]);
                let vs = quad.iter().map(|v| v.uv[1]);
                let (u0, u1) = (us.clone().fold(f32::MAX, f32::min), us.fold(f32::MIN, f32::max));
                let (v0, v1) = (vs.clone().fold(f32::MAX, f32::min), vs.fold(f32::MIN, f32::max));
                let drew = pictures.picture(layer, &mut |picture, sampling| match sampling {
                    Sampling::Nearest => self.fill_picture(picture, (x0, y0, x1, y1), (u0, v0, u1, v1), tint),
                    Sampling::Smooth { repeat } => self.fill_filtered(picture, (x0, y0, x1, y1), (u0, v0, u1, v1), tint, repeat),
                });
                if drew {
                    continue;
                }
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
                    Some(&c) => self.draw_glyph(pictures.glyph(c), x0, y0, x1, y1, tint),
                    // A block icon: a plate through its own tint, so a
                    // garment tinted from a shared picture comes out its
                    // own colour and an empty square's faint ghost comes
                    // out faint.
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

    /// One glyph over its quad, **the way the interface's shader draws
    /// it**: four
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
    fn draw_glyph(&mut self, rows: Rows, x0: f32, y0: f32, x1: f32, y1: f32, tint: [f32; 4]) {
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

    /// A picture sampled between texels the way a linear sampler does:
    /// repeating (a paper that tiles), or held at the edge (a tile, a
    /// mark). Decoded out of sRGB first and blended by its straight alpha,
    /// as the card does.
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

    /// A picture sampled nearest, the way the interface's own sampler
    /// does, decoded out of sRGB the way an `Rgba8UnormSrgb` fetch is,
    /// and multiplied by the tint exactly as the interface's shader does.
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
fn is_a_box(quad: &[UiVertex], (x0, y0, x1, y1): (f32, f32, f32, f32)) -> bool {
    let on = |v: f32, a: f32, b: f32| (v - a).abs() < 1e-5 || (v - b).abs() < 1e-5;
    quad.iter().all(|v| on(v.position[0], x0, x1) && on(v.position[1], y0, y1))
}

pub fn edge(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// Which character each (layer, u, v) is, so text can be drawn back.
fn glyph_lookup(font: FontAtlas) -> std::collections::HashMap<(u32, i32, i32), char> {
    ORDER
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

