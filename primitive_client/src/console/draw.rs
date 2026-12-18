//! **The console on the screen**: the top half of the glass, the log over
//! the line being typed, and what Tab would offer hanging under it.
//!
//! Laid out in the interface's own space (y in [-1, 1], x in [-aspect,
//! aspect]) from a [`Layout`], like every screen. **One function says where
//! everything is ([`frame`]), and both the drawing and the hit-test read
//! it**, so a candidate is clicked where it is drawn at every interface size
//! -- the rule CLAUDE.md holds every screen to, and the tests in
//! `console_tests` hold this one to.
//!
//! Why the top half and the whole width, the way the consoles it is named
//! after have it: the log is lines of a hundred characters (`[F3]` is three
//! hundred), and a box in a corner would wrap every one of them into a
//! paragraph. Half the height leaves the crosshair's half of the world in
//! view, so a setting typed is a setting seen.
//!
//! Rejected: growing the console about its top edge with the interface size,
//! the way the chat is grown about its corner. Grown, a full-width panel
//! runs off both sides of the glass; so the panel stays the half and it is
//! the *writing* in it that grows ([`Layout::at`]), and the page holds fewer
//! rows at a bigger size rather than leaving the screen.

use std::time::Instant;

use crate::engine::texture::FontAtlas;
use crate::ui::hotbar::HotbarVertex;
use crate::ui::lang::{Language, Msg};
use crate::ui::widgets::{self, Layout, Painter, Rect};

use super::{Console, Kind};

/// One row of the log, unscaled: the chat's own leading.
const ROW: f32 = 0.044;
/// The margin inside the panel, unscaled.
const PAD: f32 = 0.022;
/// The scroll bar down the log's right edge, unscaled.
const TRACK: f32 = 0.008;
/// How many candidates hang under the line at most.
pub const COMPLETION_ROWS: usize = 8;
/// How wide the list of candidates is, unscaled: the longest command
/// (`shadow_resolution`) and a little.
const COMPLETION_WIDTH: f32 = 0.62;
/// The gap between the panel and the list under it.
const GAP: f32 = 0.008;
/// How far Page Up moves the log.
pub const PAGE_ROWS: usize = 10;
/// The most the writing grows with the interface size: past it the half of
/// the screen holds too few rows to be a log.
const MOST_GROWTH: f32 = 1.6;

const PANEL: [f32; 4] = [0.0048, 0.0044, 0.0040, 0.90];
const INPUT_PLATE: [f32; 4] = [0.0080, 0.0074, 0.0068, 0.96];
const EDGE: [f32; 4] = [0.1714, 0.1470, 0.1221, 1.0];
const SELECTION: [f32; 4] = [0.18, 0.16, 0.12, 0.9];
const TRACK_INK: [f32; 4] = [0.06, 0.055, 0.05, 0.9];
const THUMB_INK: [f32; 4] = [0.32, 0.29, 0.24, 1.0];
/// What the process printed: quieter than anything a command said, because
/// it is the background the commands are read against.
const PRINTED: [f32; 4] = [0.5520, 0.5029, 0.4233, 1.0];

/// Where everything is, for one layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub panel: Rect,
    pub log: Rect,
    pub input: Rect,
    pub track: Rect,
    /// The writing's size.
    pub scale: f32,
    /// One row's height.
    pub row: f32,
    /// How many rows of log fit.
    pub rows: usize,
    /// How much the writing grew.
    pub growth: f32,
}

/// The console's frame at this layout.
pub fn frame(layout: Layout) -> Frame {
    let aspect = layout.aspect();
    let growth = layout.at(1.0).clamp(0.5, MOST_GROWTH);
    let scale = crate::ui::style::size(crate::ui::style::Text::Overlay) * growth;
    let row = ROW * growth;
    let pad = PAD * growth;
    let panel = Rect::new(-aspect, 0.0, aspect, 1.0);
    let input = Rect::new(-aspect + pad, panel.y0 + pad, aspect - pad, panel.y0 + pad + row * 1.3);
    // The title's band over the log: one row.
    let log_top = panel.y1 - pad - row;
    let track = Rect::new(aspect - pad - TRACK * growth, input.y1 + pad * 0.6, aspect - pad, log_top);
    let log = Rect::new(-aspect + pad, track.y0, track.x0 - pad * 0.5, log_top);
    let rows = ((log.height() / row).floor() as usize).max(1);
    Frame { panel, log, input, track, scale, row, rows, growth }
}

/// The rectangle of candidate `index` under the line.
pub fn completion_row(frame: &Frame, index: usize) -> Rect {
    let top = frame.panel.y0 - GAP * frame.growth - index as f32 * frame.row;
    let x0 = frame.input.x0;
    Rect::new(x0, top - frame.row, x0 + COMPLETION_WIDTH * frame.growth, top)
}

/// Which candidate a point is on, if any: **the inverse of
/// [`completion_row`]**, worked out from the same numbers rather than by
/// searching the rectangles, so a test can hold the two to each other.
pub fn completion_at(frame: &Frame, count: usize, at: (f32, f32)) -> Option<usize> {
    let (x, y) = at;
    let x0 = frame.input.x0;
    if x < x0 || x >= x0 + COMPLETION_WIDTH * frame.growth {
        return None;
    }
    let below = frame.panel.y0 - GAP * frame.growth - y;
    if below <= 0.0 {
        return None;
    }
    let index = (below / frame.row).floor() as usize;
    (index < count.min(COMPLETION_ROWS)).then_some(index)
}

/// What a click on the console's part of the screen means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clicked {
    /// A candidate under the line.
    Candidate(usize),
    /// Somewhere on the panel: the console keeps the click.
    Panel,
}

// The prompt and the invisible part of a long command take no clicks.
// Use exactly the slice the painter shows, even while dragging past it.
fn line_window(f: &Frame, field: &crate::ui::field::TextField) -> (f32, usize, usize) {
    let start = f.input.x0 + 0.010 * f.growth + widgets::measure("> ", f.scale);
    let (from, to) = widgets::window(field.text(), field.caret(), f.scale, f.input.x1 - start - 0.02 * f.growth);
    (start, from, to)
}

pub fn caret_at(console: &Console, layout: Layout, at: (f32, f32), dragging: bool) -> Option<usize> {
    let f = frame(layout);
    let field = &console.state.input;
    let (start, from, to) = line_window(&f, field);
    (dragging || f.input.contains(at.0, at.1)).then(|| widgets::caret_in_run(field.text(), from, to, f.scale, start, at.0))
}

/// What `at` is on, with the console open: a candidate, the panel, or
/// nothing of the console's (the world below it).
pub fn clicked(console: &Console, layout: Layout, at: (f32, f32)) -> Option<Clicked> {
    let frame = frame(layout);
    let (list, _) = console.shown_completion();
    if let Some(index) = completion_at(&frame, list.len(), at) {
        return Some(Clicked::Candidate(index));
    }
    frame.panel.contains(at.0, at.1).then_some(Clicked::Panel)
}

fn ink(kind: Kind) -> [f32; 4] {
    match kind {
        Kind::Printed => PRINTED,
        Kind::Typed => widgets::ink::accent(),
        Kind::Reply => widgets::ink::text(),
        Kind::Error => widgets::ink::danger(),
    }
}

/// A line as the font can draw it: a character it has no glyph for is a
/// `?`, not a hole -- the log is whatever the process printed, and a degree
/// sign in a server's line should not leave a gap that reads as a space.
fn drawable(text: &str) -> String {
    text.chars().map(|c| if c == ' ' || crate::engine::texture::has_glyph(c) { c } else { '?' }).collect()
}

/// Draws the console, if it is open, onto `out`.
pub fn build_into(
    console: &Console,
    font: FontAtlas,
    layout: Layout,
    language: Language,
    now: Instant,
    out: &mut Vec<HotbarVertex>,
) {
    if !console.is_open() {
        return;
    }
    let f = frame(layout);
    let mut p = Painter::onto(font, std::mem::take(out));
    let text_top = |row_bottom: f32| row_bottom + widgets::cell_height(f.scale) - 0.004 * f.growth;

    p.quad(f.panel, PANEL);
    p.quad(Rect::new(f.panel.x0, f.panel.y0, f.panel.x1, f.panel.y0 + 0.003), EDGE);

    // The title and the keys, on the band over the log: the console's own
    // fixed words, in the player's language (the commands stay English).
    let band = f.log.y1;
    p.text(language.text(Msg::DevConsoleTitle), f.log.x0, text_top(band), f.scale, widgets::ink::accent());
    let hint = language.text(Msg::DevConsoleKeys);
    let hint_x = f.track.x1 - widgets::measure(hint, f.scale);
    p.text(hint, hint_x, text_top(band), f.scale, PRINTED);

    // The log, newest at the bottom, each line wrapped to the page and only
    // as many lines wrapped as the page shows.
    let width = f.log.width();
    let mut rows: Vec<(String, Kind)> = Vec::new();
    let wanted = f.rows + console.state.scroll;
    for line in console.state.log.iter().rev() {
        let wrapped = widgets::wrap_to(&drawable(&line.text), f.scale, width);
        for part in wrapped.into_iter().rev() {
            rows.push((part, line.kind));
        }
        if rows.len() >= wanted + f.rows {
            break;
        }
    }
    // What the wheel may do: worked out here, where the rows exist. A page
    // of rows beyond what was wrapped is always there to scroll into, so a
    // long log scrolls a page at a time without wrapping all of it.
    let more_beyond = rows.len() >= wanted + f.rows;
    let ceiling = rows.len().saturating_sub(f.rows) + if more_beyond { f.rows } else { 0 };
    console.state.max_scroll.set(ceiling);
    let scroll = console.state.scroll.min(ceiling);
    let mut y = f.log.y0;
    for (text, kind) in rows.iter().skip(scroll).take(f.rows) {
        p.text(text, f.log.x0, text_top(y), f.scale, ink(*kind));
        y += f.row;
    }

    // Where in the log the page is.
    p.quad(f.track, TRACK_INK);
    let total = (rows.len() + if more_beyond { f.rows } else { 0 }).max(1);
    if total > f.rows {
        let share = f.rows as f32 / total as f32;
        let height = (f.track.height() * share).max(f.row * 0.5);
        let from_bottom = (scroll as f32 / total as f32) * f.track.height();
        let y0 = (f.track.y0 + from_bottom).min(f.track.y1 - height);
        p.quad(Rect::new(f.track.x0, y0, f.track.x1, y0 + height), THUMB_INK);
    }

    // The line being typed.
    p.quad(f.input, INPUT_PLATE);
    p.border(f.input, 0.002, EDGE);
    let prompt = "> ";
    let left = f.input.x0 + 0.010 * f.growth;
    let baseline = f.input.y0 + (f.input.height() - widgets::cell_height(f.scale)) / 2.0;
    p.text(prompt, left, text_top(baseline), f.scale, widgets::ink::accent());
    let field = &console.state.input;
    let text = field.text();
    let (start, from, to) = line_window(&f, field);
    if let Some((low, high)) = field.selection() {
        let (low, high) = (low.clamp(from, to), high.clamp(from, to));
        if high > low {
            let x0 = start + widgets::measure(&text[from..low], f.scale);
            let x1 = start + widgets::measure(&text[from..high], f.scale);
            p.quad(Rect::new(x0, baseline - 0.004, x1, baseline + widgets::cell_height(f.scale)), SELECTION);
        }
    }
    p.text(&text[from..to], start, text_top(baseline), f.scale, widgets::ink::text());
    if console.caret_on(now) {
        let at = field.caret().clamp(from, to);
        let x = start + widgets::measure(&text[from..at], f.scale);
        p.quad(
            Rect::new(x + 0.002, baseline - 0.002, x + 0.002 + 0.008 * f.growth, baseline + widgets::cell_height(f.scale)),
            widgets::ink::text(),
        );
    }

    // What Tab offers, hanging under the line over the world -- where the
    // eye is while typing, and where it covers no log.
    let (list, chosen) = console.shown_completion();
    let shown = list.len().min(COMPLETION_ROWS);
    if shown > 0 {
        let first = completion_row(&f, 0);
        let last = completion_row(&f, shown - 1);
        let plate = Rect::new(first.x0, last.y0, first.x1, first.y1);
        p.quad(plate, PANEL);
        p.border(plate, 0.002, EDGE);
        for (index, word) in list.iter().take(shown).enumerate() {
            let rect = completion_row(&f, index);
            if chosen == Some(index) {
                p.quad(rect, SELECTION);
            }
            let colour = if chosen == Some(index) { widgets::ink::accent() } else { widgets::ink::text() };
            let room = rect.width() - 0.02 * f.growth;
            let word = widgets::fit(word, f.scale, room);
            p.text(&word, rect.x0 + 0.010 * f.growth, text_top(rect.y0 + 0.004 * f.growth), f.scale, colour);
        }
        if list.len() > shown {
            let more = format!("+{}", list.len() - shown);
            let rect = completion_row(&f, shown - 1);
            p.text(&more, rect.x1 - widgets::measure(&more, f.scale) - 0.01 * f.growth, text_top(rect.y0), f.scale, PRINTED);
        }
    }
    *out = p.into_vertices();
}
