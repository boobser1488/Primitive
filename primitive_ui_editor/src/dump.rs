//! `--dump`: every screen written to a folder as a picture and a JSON
//! description, for the Python editor (`tools/ui_editor`).
//!
//! ```text
//! primitive_ui_editor --dump <dir> [--screen <key|number>] [--preset <n>] [--lang ru|en] [style.toml]
//! ```
//!
//! For each screen x preset x language asked for: `<key>_<preset>_<lang>.png`
//! and `<key>_<preset>_<lang>.json`; and always `index.json`, the list of
//! screens, presets and languages there are.
//!
//! ## Why the editor is Python and the pictures are Rust
//!
//! The owner asked for an editor he can change without a Rust build: an
//! afternoon's idea for the editor -- a new panel, a new shortcut -- used
//! to cost a rebuild of the client underneath it. The candidates:
//!
//! * **The whole editor in Rust** (`app.rs`, still here). Faithful, and
//!   every change to it is a link of the game's client.
//! * **The whole editor in Python**, screens and all. Would need a second
//!   description of every screen's layout -- the failure `style::place`
//!   exists to make impossible: an editor moving a button that is not
//!   where the game draws it.
//! * **The pictures and rectangles from the game's own code, the editing
//!   in Python** (chosen). This file is the whole boundary: it changes when
//!   the game's screens do, which is when the client is being built anyway,
//!   and never when the editor does.
//!
//! **What a rectangle is.** Pixels of the picture, origin top left, y down:
//! `[x, y, w, h]`. `rect` is where the element is with the sheet in force
//! (its `base` moved and grown by its override); `base` is where it would
//! be with no override at all. A move of `d` pixels is an `offset` of
//! `d * units_per_px` (y negated: the sheet's y is up), because the frame
//! loop grows the screen by `grow` after the sheet has placed it -- the same
//! sum `App::drag_to` does.

use std::fmt::Write as _;
use std::path::Path;

use primitive::editor_api::preview::{self, Built, Shot};
use primitive::editor_api::style::{self, to_hex, Style};
use primitive::editor_api::{Language, Layout, Rect};

use crate::app::PRESETS;

/// The languages the dump writes, by the code a file name carries.
pub const LANGUAGES: &[(&str, Language)] = &[("ru", Language::Russian), ("en", Language::English)];

/// What to write: `None` is all of them.
#[derive(Default)]
pub struct Ask {
    pub screen: Option<String>,
    pub preset: Option<usize>,
    pub language: Option<String>,
}

pub fn preset_key(i: usize) -> String {
    let (_, w, h, touch) = PRESETS[i];
    format!("{w}x{h}{}", if touch { "_touch" } else { "" })
}

/// Writes what `ask` names into `dir`, answering how many screens it wrote.
pub fn dump(sheet: &Style, sheet_path: &Path, dir: &Path, ask: &Ask) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    preview::wear_the_skin();
    style::publish(sheet.clone());
    // Not fatal: the Python editor runs several of these at once into one
    // folder, and two writing the same index is a sharing violation on
    // Windows for whichever is second -- with the same text in it.
    let _ = std::fs::write(dir.join("index.json"), index(sheet, sheet_path));
    let mut written = 0;
    for (n, &shot) in Shot::ALL.iter().enumerate() {
        if let Some(want) = &ask.screen {
            if want != shot.key() && want.parse::<usize>().ok() != Some(n) {
                continue;
            }
        }
        for (preset, &(_, w, h, touch)) in PRESETS.iter().enumerate() {
            if ask.preset.is_some_and(|p| p != preset) {
                continue;
            }
            for &(code, language) in LANGUAGES {
                if ask.language.as_deref().is_some_and(|l| l != code) {
                    continue;
                }
                let built = preview::build(shot, language, w, h, 1.0, touch);
                let stem = format!("{}_{}_{code}", shot.key(), preset_key(preset));
                let picture = preview::paint(&built, w, h).to_rgba8();
                let image = image::RgbaImage::from_raw(w, h, picture).ok_or("a picture of the wrong size")?;
                // Written beside and renamed over: the Python editor
                // watches for these files, and a half-written PNG read in
                // the middle of a save is a picture that fails to load.
                let png = dir.join(format!("{stem}.png"));
                let part = dir.join(format!("{stem}.png.part"));
                image.save_with_format(&part, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                std::fs::rename(&part, &png).map_err(|e| e.to_string())?;
                let json = describe(shot, &built, sheet, (w, h, touch), code);
                std::fs::write(dir.join(format!("{stem}.json")), json).map_err(|e| e.to_string())?;
                written += 1;
            }
        }
    }
    if written == 0 {
        return Err(format!("no screen is called {:?}", ask.screen.as_deref().unwrap_or("")));
    }
    Ok(written)
}

/// Interface units to the picture's pixels, `[x, y, w, h]` from the top left.
pub fn to_px(r: Rect, (w, h): (u32, u32)) -> [f32; 4] {
    let (wf, hf) = (w as f32, h as f32);
    let aspect = wf / hf;
    let x = (r.x0 / aspect + 1.0) * 0.5 * wf;
    let right = (r.x1 / aspect + 1.0) * 0.5 * wf;
    let top = (1.0 - r.y1) * 0.5 * hf;
    let bottom = (1.0 - r.y0) * 0.5 * hf;
    [x, top, right - x, bottom - top]
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn num(v: f32) -> String {
    // Four decimals, the sheet's own precision (`sheet::tidy`), and never
    // `NaN`, which is not JSON.
    if v.is_finite() {
        let t = (v as f64 * 10_000.0).round() / 10_000.0;
        format!("{}", if t == 0.0 { 0.0 } else { t })
    } else {
        "0".into()
    }
}

fn arr(v: &[f32]) -> String {
    format!("[{}]", v.iter().map(|&x| num(x)).collect::<Vec<_>>().join(", "))
}

/// The JSON for one screen: one element a line, so a person can read it
/// and a test can scan it.
pub fn describe(shot: Shot, built: &Built, sheet: &Style, (w, h, touch): (u32, u32, bool), lang: &str) -> String {
    let aspect = w as f32 / h as f32;
    let finger = Layout::for_screen(aspect, 1.0).with_touch(touch).finger();
    let px_per_unit = h as f32 / 2.0;
    let mut out = String::new();
    out.push_str("{\n");
    let _ = writeln!(out, "  \"screen\": {},", json_str(shot.key()));
    let _ = writeln!(out, "  \"name\": {},", json_str(shot.name()));
    let _ = writeln!(out, "  \"language\": {},", json_str(lang));
    let _ = writeln!(out, "  \"width\": {w},\n  \"height\": {h},\n  \"touch\": {touch},");
    let _ = writeln!(out, "  \"aspect\": {},", num(aspect));
    let _ = writeln!(out, "  \"grow\": {},", num(built.grow));
    // What one picture pixel is in the sheet's offset units (and back).
    let _ = writeln!(out, "  \"units_per_px\": {},", 2.0 / h as f64 / built.grow as f64);
    let _ = writeln!(out, "  \"px_per_unit\": {},", num(px_per_unit * built.grow));
    let _ = writeln!(out, "  \"finger_units\": {},", num(finger));
    let _ = writeln!(out, "  \"finger_px\": {},", num(finger * px_per_unit));
    out.push_str("  \"elements\": [\n");
    let mut first = true;
    for p in &built.places {
        if !first {
            out.push_str(",\n");
        }
        first = false;
        let base = to_px(p.base, (w, h));
        let rect = p.at.map(|r| to_px(r, (w, h))).unwrap_or(base);
        let o = sheet.element.get(&p.id).cloned().unwrap_or_default();
        let small = finger > 0.0
            && !p.id.ends_with(".title")
            && p.at.is_some_and(|r| r.width().min(r.height()) < finger - 1e-4);
        let _ = write!(
            out,
            "    {{\"id\": {}, \"rect\": {}, \"base\": {}, \"hidden\": {}, \"small_for_finger\": {small}, \
             \"offset\": {}, \"size\": {}, \"scale\": {}, \"colour\": {}}}",
            json_str(&p.id),
            arr(&rect),
            arr(&base),
            p.at.is_none(),
            o.offset.map_or("null".into(), |v| arr(&v)),
            o.size.map_or("null".into(), |v| arr(&v)),
            o.scale.map_or("null".into(), num),
            o.colour.map_or("null".into(), |c| json_str(&to_hex(c.0))),
        );
    }
    out.push_str("\n  ]\n}\n");
    out
}

/// The screens, presets and languages, and the sheet's global values.
fn index(sheet: &Style, path: &Path) -> String {
    let screens: Vec<String> = Shot::ALL
        .iter()
        .map(|s| format!("    {{\"key\": {}, \"name\": {}}}", json_str(s.key()), json_str(s.name())))
        .collect();
    let presets: Vec<String> = (0..PRESETS.len())
        .map(|i| {
            let (_, w, h, touch) = PRESETS[i];
            format!("    {{\"key\": {}, \"width\": {w}, \"height\": {h}, \"touch\": {touch}}}", json_str(&preset_key(i)))
        })
        .collect();
    let t = &sheet.type_scale;
    let c = &sheet.colour;
    let m = &sheet.material;
    let hex = |c: style::Colour| json_str(&to_hex(c.0));
    let mat = |m: style::Material| json_str(&format!("{m:?}").to_lowercase());
    format!(
        "{{\n  \"sheet_path\": {},\n  \"screens\": [\n{}\n  ],\n  \"presets\": [\n{}\n  ],\n  \"languages\": [{}],\n  \
         \"sheet\": {{\n    \"type\": {{\"display\": {}, \"title\": {}, \"heading\": {}, \"body\": {}, \"caption\": {}, \
         \"note\": {}, \"count\": {}, \"overlay\": {}}},\n    \
         \"rhythm\": {{\"leading\": {}, \"title_air\": {}, \"title_to_body\": {}}},\n    \
         \"space\": {{\"pad\": {}, \"gap\": {}, \"button_text\": {}}},\n    \
         \"colour\": {{\"text\": {}, \"faded\": {}, \"accent\": {}, \"danger\": {}, \"good\": {}, \"gold\": {}, \"system\": {}, \
         \"on_light\": {{\"text\": {}, \"faded\": {}, \"accent\": {}, \"danger\": {}, \"good\": {}}}}},\n    \
         \"material\": {{\"menu\": {}, \"world\": {}, \"reading\": {}, \"bag\": {}, \"system\": {}}}\n  }}\n}}\n",
        json_str(&path.display().to_string()),
        screens.join(",\n"),
        presets.join(",\n"),
        LANGUAGES.iter().map(|(c, _)| json_str(c)).collect::<Vec<_>>().join(", "),
        num(t.display),
        num(t.title),
        num(t.heading),
        num(t.body),
        num(t.caption),
        num(t.note),
        num(t.count),
        num(t.overlay),
        num(sheet.rhythm.leading),
        num(sheet.rhythm.title_air),
        num(sheet.rhythm.title_to_body),
        num(sheet.space.pad),
        num(sheet.space.gap),
        num(sheet.space.button_text),
        hex(c.text),
        hex(c.faded),
        hex(c.accent),
        hex(c.danger),
        hex(c.good),
        hex(c.gold),
        hex(c.system),
        hex(c.on_light.text),
        hex(c.on_light.faded),
        hex(c.on_light.accent),
        hex(c.on_light.danger),
        hex(c.on_light.good),
        mat(m.menu),
        mat(m.world),
        mat(m.reading),
        mat(m.bag),
        mat(m.system),
    )
}
