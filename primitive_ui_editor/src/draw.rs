//! The editor's own drawing: a byte buffer the size of the window, with
//! the game's screen scaled into it and the panel written over it in the
//! game's own bitmap font.
//!
//! **On the CPU, uploaded once a frame as one texture**, rather than a
//! second interface toolkit. The panel is a few hundred rectangles and
//! some text; the screen is already pixels (`preview::Canvas`). An
//! immediate-mode GUI crate (egui) would be a large new dependency tree
//! for a tool, and a second font that is not the game's -- and the
//! window would then be the one place in this repository that does not
//! draw with the game's letters. The cost is that the panel is plain.

use primitive::editor_api::{glyph, GLYPH_HEIGHT, GLYPH_WIDTH};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PxRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PxRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Frame {
    pub fn new(w: u32, h: u32) -> Self {
        Self { w, h, px: vec![0; (w * h * 4) as usize] }
    }

    pub fn clear(&mut self, c: [u8; 4]) {
        for p in self.px.chunks_exact_mut(4) {
            p.copy_from_slice(&c);
        }
    }

    pub fn fill(&mut self, r: PxRect, c: [u8; 4]) {
        let x0 = r.x.round().max(0.0) as i64;
        let y0 = r.y.round().max(0.0) as i64;
        let x1 = ((r.x + r.w).round() as i64).min(self.w as i64);
        let y1 = ((r.y + r.h).round() as i64).min(self.h as i64);
        let a = c[3] as u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * self.w as i64 + x) * 4) as usize;
                for (k, &channel) in c.iter().enumerate().take(3) {
                    self.px[i + k] = ((channel as u32 * a + self.px[i + k] as u32 * (255 - a)) / 255) as u8;
                }
                self.px[i + 3] = 255;
            }
        }
    }

    pub fn outline(&mut self, r: PxRect, c: [u8; 4], t: f32) {
        self.fill(PxRect::new(r.x - t, r.y - t, r.w + 2.0 * t, t), c);
        self.fill(PxRect::new(r.x - t, r.y + r.h, r.w + 2.0 * t, t), c);
        self.fill(PxRect::new(r.x - t, r.y, t, r.h), c);
        self.fill(PxRect::new(r.x + r.w, r.y, t, r.h), c);
    }

    /// Writes `text` in the game's font, `scale` window pixels a font pixel.
    pub fn text(&mut self, x: f32, y: f32, text: &str, c: [u8; 4], scale: f32) {
        let mut cx = x;
        for ch in text.chars() {
            let rows = glyph(ch);
            for (row, bits) in rows.iter().enumerate().take(GLYPH_HEIGHT) {
                for col in 0..GLYPH_WIDTH {
                    if bits & (1 << (GLYPH_WIDTH - 1 - col)) != 0 {
                        self.fill(PxRect::new(cx + col as f32 * scale, y + row as f32 * scale, scale, scale), c);
                    }
                }
            }
            cx += GLYPH_WIDTH as f32 * scale;
        }
    }

    /// The game's screen, `w` x `h` sRGB bytes, drawn at `(x, y)` scaled by
    /// `s` -- averaged over four samples a pixel when it is shrunk, so a
    /// one-pixel letter stroke greys rather than vanishing.
    pub fn blit_scaled(&mut self, src: &[u8], w: u32, h: u32, (x, y, s): (f32, f32, f32)) {
        if src.len() < (w * h * 4) as usize || s <= 0.0 {
            return;
        }
        let dw = (w as f32 * s).floor() as i64;
        let dh = (h as f32 * s).floor() as i64;
        let (ox, oy) = (x as i64, y as i64);
        let offsets: &[(f32, f32)] = if s < 1.0 { &[(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] } else { &[(0.5, 0.5)] };
        for dy in 0..dh {
            let ty = oy + dy;
            if ty < 0 || ty >= self.h as i64 {
                continue;
            }
            for dx in 0..dw {
                let tx = ox + dx;
                if tx < 0 || tx >= self.w as i64 {
                    continue;
                }
                let mut sum = [0u32; 3];
                for (fx, fy) in offsets {
                    let sx = (((dx as f32 + fx) / s) as u32).min(w - 1);
                    let sy = (((dy as f32 + fy) / s) as u32).min(h - 1);
                    let i = ((sy * w + sx) * 4) as usize;
                    for k in 0..3 {
                        sum[k] += src[i + k] as u32;
                    }
                }
                let n = offsets.len() as u32;
                let o = ((ty * self.w as i64 + tx) * 4) as usize;
                for (k, total) in sum.iter().enumerate() {
                    self.px[o + k] = (total / n) as u8;
                }
                self.px[o + 3] = 255;
            }
        }
    }
}
