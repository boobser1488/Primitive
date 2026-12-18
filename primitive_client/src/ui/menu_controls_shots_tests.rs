use super::*;
use crate::engine::font::{glyph, lit, CELL, GLYPH_WIDTH};
use crate::engine::texture::{FontAtlas, GLYPHS};
use crate::ui::hotbar::{HotbarVertex, UNTEXTURED};

/// The window a picture is taken through.
#[derive(Clone, Copy)]
struct Shot {
    width: u32,
    height: u32,
    scale: f32,
}

impl Shot {
    fn aspect(&self) -> f32 {
        self.width as f32 / self.height as f32
    }
}

/// UVs come back through a float; a rounded key compares them safely.
fn uv_key(v: f32) -> i32 {
    (v * 10_000.0).round() as i32
}

/// Fills one rectangle in interface coordinates, blended by its alpha.
fn fill(pixels: &mut [[u8; 4]], shot: Shot, r: (f32, f32, f32, f32), tint: [f32; 4]) {
    let (w, h) = (shot.width as i32, shot.height as i32);
    let to_x = |x: f32| ((x / shot.aspect() + 1.0) * 0.5 * shot.width as f32).round() as i32;
    // Y is up in interface coordinates and down in an image.
    let to_y = |y: f32| ((1.0 - (y + 1.0) * 0.5) * shot.height as f32).round() as i32;
    let (px0, px1) = (to_x(r.0).max(0), to_x(r.2).min(w));
    let (py0, py1) = (to_y(r.3).max(0), to_y(r.1).min(h));
    let alpha = tint[3].clamp(0.0, 1.0);
    for y in py0..py1 {
        for x in px0..px1 {
            let at = (y * w + x) as usize;
            let under = pixels[at];
            for channel in 0..3 {
                let over = tint[channel].clamp(0.0, 1.0) * 255.0;
                pixels[at][channel] =
                    (under[channel] as f32 * (1.0 - alpha) + over * alpha).round() as u8;
            }
        }
    }
}

/// Stamps one letter off the same bitmap font the game draws with,
/// because most layout mistakes are text mistakes.
fn draw_glyph(
    pixels: &mut [[u8; 4]],
    shot: Shot,
    c: char,
    r: (f32, f32, f32, f32),
    tint: [f32; 4],
) {
    let (w, h) = (r.2 - r.0, r.3 - r.1);
    let rows = glyph(c);
    for row in 0..CELL {
        for column in 0..GLYPH_WIDTH {
            if !lit(&rows, row, column) {
                continue;
            }
            let px0 = r.0 + w * column as f32 / GLYPH_WIDTH as f32;
            let py1 = r.3 - h * row as f32 / CELL as f32;
            fill(
                pixels,
                shot,
                (px0, py1 - h / CELL as f32, px0 + w / GLYPH_WIDTH as f32, py1),
                tint,
            );
        }
    }
}

fn write(path: &str, shot: Shot, vertices: &[HotbarVertex], font: FontAtlas) {
    let glyphs: std::collections::HashMap<(u32, i32, i32), char> = GLYPHS
        .chars()
        .map(|c| {
            let (layer, u, v) = font.place(c);
            ((layer, uv_key(u), uv_key(v)), c)
        })
        .collect();
    // A mid-grey ground, so a panel nearly the colour of the
    // background shows up as the problem it is.
    let mut pixels = vec![[70u8, 78, 92, 255]; (shot.width * shot.height) as usize];
    for quad in vertices.chunks_exact(6) {
        let xs = quad.iter().map(|v| v.position[0]);
        let ys = quad.iter().map(|v| v.position[1]);
        let r = (
            xs.clone().fold(f32::MAX, f32::min),
            ys.clone().fold(f32::MAX, f32::min),
            xs.fold(f32::MIN, f32::max),
            ys.fold(f32::MIN, f32::max),
        );
        let tint = quad[0].tint;
        match quad[0].tex_layer {
            UNTEXTURED => fill(&mut pixels, shot, r, tint),
            // A glyph quad's corner is its *smallest* uv, whichever
            // corner happens to come first in the run.
            layer => {
                let at = (
                    layer,
                    uv_key(quad.iter().map(|v| v.uv[0]).fold(f32::MAX, f32::min)),
                    uv_key(quad.iter().map(|v| v.uv[1]).fold(f32::MAX, f32::min)),
                );
                if let Some(&c) = glyphs.get(&at) {
                    draw_glyph(&mut pixels, shot, c, r, tint);
                }
            }
        }
    }
    let mut flat = Vec::with_capacity(pixels.len() * 4);
    for pixel in &pixels {
        flat.extend_from_slice(pixel);
    }
    let image: image::RgbaImage = image::ImageBuffer::from_raw(shot.width, shot.height, flat)
        .expect("the buffer is the right size");
    image.save(path).expect("write png");
    println!("wrote {path}");
}

#[test]
#[ignore = "a tool: writes PNGs of the key-bindings screen for a person to look at"]
fn keybind_shots() {
    let out = std::env::var("KEYBIND_SHOT_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    // The same resolution the game packs the font at, so the text in
    // the picture is the text the game would draw.
    let font = FontAtlas::for_size(32, 1_000);
    let worlds =
        Worlds::load(std::env::temp_dir().join("primitive-keybind-shots-no-such-folder"));
    let mut settings = ClientSettings::default();
    // A phone is a different layout, not a different size, so it is
    // named in the file rather than left to be guessed at.
    let touch = if crate::ui::lang::touch_primary() { "_touch" } else { "" };

    for shot in [
        Shot { width: 1280, height: 720, scale: 1.0 },
        Shot { width: 1920, height: 1080, scale: 1.0 },
        // The phone this pass was for, and the same interface size
        // on a window with half the pixels: the shape that runs out
        // of room first.
        Shot { width: 2712, height: 1220, scale: 1.5 },
        Shot { width: 1280, height: 720, scale: 1.5 },
    ] {
        for (language, tag) in [(Language::English, "en"), (Language::Russian, "ru")] {
            settings.language = language;
            let mut menu = Menu::new(ServerList::default());
            menu.screen = Screen::Controls;
            let ctx = MenuContext {
                version: "test",
                font,
                settings: &settings,
                worlds: &worlds,
                background: Backdrop::Bare,
                layout: widgets::Layout::for_screen(shot.aspect(), shot.scale),
            };
            let mut vertices = Vec::new();
            menu.build_into(&ctx, &mut vertices);
            let name = format!(
                "{out}/keybinds_{}x{}_s{}{touch}_{tag}.png",
                shot.width, shot.height, shot.scale
            );
            write(&name, shot, &vertices, font);
        }
    }
}
