//! Every screen the editor can show, in every language the game speaks,
//! at a desktop's shape and a phone's: no line of text leaves the thing
//! it is written on, lands on another line, or falls off the glass.
//!
//! **Why one sweep rather than a guard per screen.** The guards this
//! crate already had were written screen by screen, each after a player
//! found the screen it guards -- `ВКЛ/ВЫКЛ` wider than its switch, a
//! count on the lip of its slot, a title under its own rule -- and every
//! one was written in the language the bug was found in. A word that
//! fits in English and not in Polish was found by a Polish player or not
//! at all. This walks `preview::Shot::ALL` against `Language` and asks
//! the three questions of all of them, so a new screen or a new string
//! is checked by being added, not by somebody remembering to.
//!
//! What is measured is the painter's own record of what it drew
//! (`while_recording_text`, `while_recording_furniture`): the box each
//! line occupies and each button, field and panel, in the space they were
//! drawn in. Not the pixels -- a pixel cannot say which word it belongs
//! to, and the failure message has to.

use crate::ui::lang::Language;
use crate::ui::preview::{self, Shot};
use crate::ui::widgets::{
    crossing, descender_slack, holds, while_recording_furniture, while_recording_text, Furniture, Placed, Rect,
    Written, PIXEL,
};

const LANGUAGES: [Language; 4] = [Language::English, Language::SimpleEnglish, Language::Russian, Language::Polish];

/// The windows the sweep is taken at: a 16:9 desktop, a squarer one
/// (where the pack's rail loses its words), and the 2712x1220 phone the
/// touch layout was built for, with a finger.
const WINDOWS: [(u32, u32, f32, bool); 3] = [(1280, 720, 1.0, false), (1024, 768, 1.0, false), (2712, 1220, 1.0, true)];

/// One screen, built and recorded.
struct Seen {
    name: String,
    lines: Vec<Written>,
    furniture: Vec<Placed>,
    aspect: f32,
    grow: f32,
    shot: Shot,
}

fn every_screen() -> Vec<Seen> {
    let mut seen = Vec::new();
    for &shot in Shot::ALL {
        for language in LANGUAGES {
            for (w, h, scale, touch) in WINDOWS {
                let ((built, furniture), lines) =
                    while_recording_text(|| while_recording_furniture(|| preview::build(shot, language, w, h, scale, touch)));
                seen.push(Seen {
                    name: format!("{} {:?} {w}x{h}", shot.key(), language),
                    lines,
                    furniture,
                    aspect: w as f32 / h as f32,
                    grow: built.grow,
                    shot,
                });
            }
        }
    }
    seen
}

/// The part of a line's box its letters can stand in: the cell less the
/// descender rows a line of capitals leaves empty, and less a font pixel
/// of air on the other three sides. What a reader would call "the word".
fn ink(line: &Written) -> Rect {
    let r = line.rect;
    let air = PIXEL * line.scale;
    Rect::new(r.x0 + air, r.y0 + descender_slack(line.scale), r.x1 - air, r.y1 - air)
}

/// Fails with every problem at once, a screen to a line, so one run says
/// all that is wrong rather than the first thing.
fn report(what: &str, problems: Vec<String>) {
    assert!(
        problems.is_empty(),
        "{} {what}:\n{}{}",
        problems.len(),
        problems.iter().take(60).cloned().collect::<Vec<_>>().join("\n"),
        if problems.len() > 60 { "\n..." } else { "" },
    );
}

#[test]
fn no_line_of_text_runs_out_of_the_button_field_or_panel_it_is_written_on_in_any_language() {
    let mut problems = Vec::new();
    for screen in every_screen() {
        for line in &screen.lines {
            let word = ink(line);
            for piece in &screen.furniture {
                let kind = match piece.what {
                    Furniture::Button => "button",
                    Furniture::Field => "field",
                    Furniture::Panel => "panel",
                    _ => continue,
                };
                if crossing(word, piece.rect, 0.0) && !holds(piece.rect, word, 0.0) {
                    problems.push(format!("{}: {:?} runs out of its {kind}", screen.name, line.text));
                }
            }
        }
    }
    problems.dedup();
    report("lines of text run out of what they are written on", problems);
}

#[test]
fn no_two_lines_of_text_are_written_over_each_other_in_any_language() {
    let mut problems = Vec::new();
    for screen in every_screen() {
        for (i, a) in screen.lines.iter().enumerate() {
            for b in &screen.lines[i + 1..] {
                // The same words a pixel apart are a line and its shadow,
                // drawn on purpose; a line and a run of itself are a line
                // in two colours -- chat letters a name over the whole
                // line in the speaker's own (`chat::Chat`).
                if a.text.contains(b.text.trim()) || b.text.contains(a.text.trim()) {
                    continue;
                }
                if crossing(ink(a), ink(b), 0.0) {
                    problems.push(format!("{}: {:?} is written over {:?}", screen.name, a.text, b.text));
                }
            }
        }
    }
    problems.dedup();
    report("pairs of lines are written over each other", problems);
}

#[test]
fn every_line_of_text_is_on_the_glass_in_any_language() {
    let mut problems = Vec::new();
    for screen in every_screen() {
        // The HUD is grown in pieces about corners of its own
        // (`preview::Shot::Hud`), so a line's place before growing says
        // nothing about where it lands; its gauges have their own guard.
        if screen.shot == Shot::Hud {
            continue;
        }
        // Lines are recorded before the frame loop grows the screen about
        // the middle, so the glass is shrunk by the same factor instead.
        let (half_w, half_h) = (screen.aspect / screen.grow, 1.0 / screen.grow);
        let glass = Rect::new(-half_w, -half_h, half_w, half_h);
        for line in &screen.lines {
            if !holds(glass, ink(line), 0.0) {
                problems.push(format!("{}: {:?} is off the glass", screen.name, line.text));
            }
        }
    }
    problems.dedup();
    report("lines of text are off the glass", problems);
}
