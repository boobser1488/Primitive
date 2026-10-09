//! Every screen the editor can show, in every state `preview::Shot`
//! knows, in every language the game speaks, at three desktop shapes and
//! a phone's, at the interface size a player starts with and at a large
//! one: no line of text leaves the thing it is written on, lands on
//! another line, crosses a rule or a slot, or falls off the glass; no two
//! controls are drawn over each other; every label stands clear of its
//! button's outline; and on a phone every button is at least a finger.
//!
//! **Why one sweep rather than a guard per screen.** The guards this
//! crate already had were written screen by screen, each after a player
//! found the screen it guards -- `ВКЛ/ВЫКЛ` wider than its switch, a
//! count on the lip of its slot, a title under its own rule -- and every
//! one was written in the language the bug was found in. A word that
//! fits in English and not in Polish was found by a Polish player or not
//! at all. This walks `preview::Shot::ALL` against `Language`, window and
//! size and asks every question of all of them, so a new screen or a new
//! string is checked by being added, not by somebody remembering to.
//!
//! **States, not only screens.** The owner's "text and elements run into
//! each other" was found on screens in the state play leaves them in --
//! a world list with a long name in it, the pack on its other pages --
//! which the sweep never built. `Shot` carries those states now
//! (`Shot::WorldsFull` and the rest), and the large interface size is in
//! the sweep because that is where a layout that only just fits stops
//! fitting.
//!
//! What is measured is the painter's own record of what it drew
//! (`while_recording_text`, `while_recording_furniture`): the box each
//! line occupies and each button, field and panel, in the space they were
//! drawn in. Not the pixels -- a pixel cannot say which word it belongs
//! to, and the failure message has to.

use crate::ui::lang::Language;
use crate::ui::preview::{self, Shot};
use crate::ui::widgets::{
    cell_inner, crossing, descender_slack, holds, while_recording_furniture, while_recording_text, Furniture, Placed,
    Rect, Written, FINGER_SIDE, HAIR, PIXEL,
};

const LANGUAGES: [Language; 4] = [Language::English, Language::SimpleEnglish, Language::Russian, Language::Polish];

/// The windows the sweep is taken at: a 16:9 desktop, an ultrawide 21:9,
/// a squarer 4:3 (where the pack's rail loses its words), and the
/// 2712x1220 phone the touch layout was built for, with a finger.
const WINDOWS: [(u32, u32, bool); 4] = [(1280, 720, false), (2560, 1080, false), (1024, 768, false), (2712, 1220, true)];

/// The interface size a desktop starts at, and a large one from the
/// settings' range (`ClientSettings::sanitize` allows 0.5 to 4.0): two
/// is where a layout that only just fits at one stops fitting.
const SIZES: [f32; 2] = [1.0, 2.0];

/// One screen, built and recorded.
struct Seen {
    name: String,
    lines: Vec<Written>,
    furniture: Vec<Placed>,
    aspect: f32,
    grow: f32,
    shot: Shot,
    touch: bool,
}

/// Every screen in every state, built once for the whole test binary:
/// eight tests ask questions of the same few thousand pictures, and
/// building them eight times is most of what the sweep would cost.
fn every_screen() -> &'static [Seen] {
    static SEEN: std::sync::OnceLock<Vec<Seen>> = std::sync::OnceLock::new();
    SEEN.get_or_init(|| {
        let mut seen = Vec::new();
        for &shot in Shot::ALL {
            for language in LANGUAGES {
                for (w, h, touch) in WINDOWS {
                    for size in SIZES {
                        let ((built, furniture), lines) = while_recording_text(|| {
                            while_recording_furniture(|| preview::build(shot, language, w, h, size, touch))
                        });
                        seen.push(Seen {
                            name: format!("{} {:?} {w}x{h} at {size}", shot.key(), language),
                            lines,
                            furniture,
                            aspect: w as f32 / h as f32,
                            grow: built.grow,
                            shot,
                            touch,
                        });
                    }
                }
            }
        }
        seen
    })
}

/// The part of a line's box its letters can stand in: the cell less the
/// descender rows a line of capitals leaves empty, and less a font pixel
/// of air on the other three sides. What a reader would call "the word".
fn ink(line: &Written) -> Rect {
    let r = line.rect;
    let air = PIXEL * line.scale;
    Rect::new(r.x0 + air, r.y0 + descender_slack(line.scale), r.x1 - air, r.y1 - air)
}

/// The same box without the font pixel of air: where the strokes are.
fn strokes(line: &Written) -> Rect {
    let r = line.rect;
    Rect::new(r.x0, r.y0 + descender_slack(line.scale), r.x1, r.y1)
}

/// A rectangle drawn `by` in from each side.
fn inset(r: Rect, by: f32) -> Rect {
    Rect::new(r.x0 + by, r.y0 + by, r.x1 - by, r.y1 - by)
}

fn is_control(what: Furniture) -> bool {
    matches!(what, Furniture::Button | Furniture::Field)
}

/// Fails with every problem at once, a screen to a line, so one run says
/// all that is wrong rather than the first thing.
fn report(what: &str, mut problems: Vec<String>) {
    problems.sort();
    problems.dedup();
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
    report("lines of text are off the glass", problems);
}

#[test]
fn no_two_buttons_or_fields_are_drawn_over_each_other_on_any_screen() {
    // The neighbour half of "elements run into each other": two controls
    // whose boxes share more than an outline's width. One drawn exactly
    // over another is the same control drawn twice (a face, then a
    // pressed face), which is not two things touching.
    let mut problems = Vec::new();
    for screen in every_screen() {
        let controls: Vec<&Placed> = screen.furniture.iter().filter(|p| is_control(p.what)).collect();
        for (i, a) in controls.iter().enumerate() {
            for b in &controls[i + 1..] {
                if a.rect == b.rect {
                    continue;
                }
                if crossing(a.rect, b.rect, HAIR) {
                    problems.push(format!("{}: a {:?} at {:?} is drawn over a {:?} at {:?}", screen.name, a.what, a.rect, b.what, b.rect));
                }
            }
        }
    }
    report("controls are drawn over each other", problems);
}

#[test]
fn every_label_stands_clear_of_the_outline_of_its_button_in_any_language() {
    // **Inside is not enough.** A label whose strokes sit on the button's
    // outline passes "does not run out of it" and still reads as the word
    // and the frame grown together -- the pack's MAP and RECIPES were
    // lettered edge to edge on a desktop. The strokes have to stand
    // inside the outline, which is a hairline in from the edge.
    let mut problems = Vec::new();
    for screen in every_screen() {
        for line in &screen.lines {
            let word = strokes(line);
            for piece in screen.furniture.iter().filter(|p| is_control(p.what)) {
                if crossing(word, piece.rect, 0.0) && !holds(inset(piece.rect, HAIR), word, 0.0) {
                    problems.push(format!("{}: {:?} touches the outline of its {:?}", screen.name, line.text, piece.what));
                }
            }
        }
    }
    report("labels touch their button's outline", problems);
}

#[test]
fn no_line_of_text_is_written_across_a_rule_or_a_slot_in_any_language() {
    // A rule is the line under a title, a slot is a square for a thing:
    // text belongs off the one and, for a stack's count, inside the room
    // the other leaves (`cell_inner`). Anything else is a word laid over
    // furniture, which is the other half of the owner's complaint.
    let mut problems = Vec::new();
    for screen in every_screen() {
        for line in &screen.lines {
            let word = ink(line);
            for piece in &screen.furniture {
                let bad = match piece.what {
                    Furniture::Rule => crossing(word, piece.rect, 0.0),
                    Furniture::Cell => crossing(word, piece.rect, 0.0) && !holds(cell_inner(piece.rect), word, PIXEL),
                    _ => false,
                };
                if bad {
                    problems.push(format!("{}: {:?} is written across a {:?}", screen.name, line.text, piece.what));
                }
            }
        }
    }
    report("lines of text cross a rule or a slot", problems);
}

#[test]
fn every_button_on_a_phone_is_at_least_a_finger_on_its_short_side() {
    // `FINGER_SIDE` is the floor a centred screen is authored against
    // (`widgets::FINGER_SIDE`): about nine millimetres on the phone this
    // was cut for, under the 48 dp Android asks of a target. Measured on
    // the glass, so a screen the frame grows is measured grown.
    let mut problems = Vec::new();
    for screen in every_screen().iter().filter(|s| s.touch && s.shot != Shot::Hud) {
        for piece in screen.furniture.iter().filter(|p| p.what == Furniture::Button) {
            let short = piece.rect.width().min(piece.rect.height()) * screen.grow;
            if short < FINGER_SIDE * 0.98 {
                problems.push(format!("{}: a button {short:.3} across, under a finger ({FINGER_SIDE})", screen.name));
            }
        }
    }
    report("buttons on a phone are smaller than a finger", problems);
}
