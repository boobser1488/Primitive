//! Every screen the editor can show, in every state `preview::Shot`
//! knows, in every language the game speaks, at every window the owner
//! plays on and across the whole range of interface sizes the settings
//! offer: **no two things on a screen are drawn over each other unless
//! one is meant to hold the other**, nothing leaves the glass, every
//! label stands clear of its button's outline, and on a phone every
//! button is at least a finger. The HUD is checked the way the frame
//! composes it -- the belt, the gauges, the chat and the first-minute
//! line together, each grown about its own corner.
//!
//! **Why one sweep rather than a guard per screen.** The guards this
//! crate already had were written screen by screen, each after a player
//! found the screen it guards -- `ВКЛ/ВЫКЛ` wider than its switch, a
//! count on the lip of its slot, a title under its own rule -- and every
//! one was written in the language the bug was found in. This walks
//! `preview::Shot::ALL` against `Language`, window and size and asks every
//! question of all of them, so a new screen or a new string is checked by
//! being added, not by somebody remembering to.
//!
//! **What the first sweep missed, and why the owner still saw overlaps.**
//! It was taken at interface size 1 and 2 only, it compared text with the
//! frame it was written on and controls with controls but never a slot
//! with a button or a panel with a panel, and it never put the HUD's
//! pieces on one screen: the belt grows about the bottom of the glass,
//! the gauges about their own corner and the chat about the bottom-left,
//! so at a large size they walk into each other in a way no single
//! screen's picture shows. Now every pair is asked, sizes run from 0.5 to
//! 4.0, and the HUD has a composite of its own.
//!
//! What is measured is the painter's own record of what it drew
//! (`while_recording_text`, `while_recording_furniture`): the box each
//! line occupies and each button, field, panel, slot, groove and rule, in
//! the space they were drawn in. Not the pixels -- a pixel cannot say
//! which word it belongs to, and the failure message has to.

use crate::ui::lang::Language;
use crate::ui::preview::{self, Shot};
use crate::ui::widgets::{
    cell_inner, crossing, descender_slack, holds, while_recording_furniture, while_recording_text, Furniture, Placed,
    Rect, Written, FINGER_SIDE, HAIR, PIXEL,
};

const LANGUAGES: [Language; 4] = [Language::English, Language::SimpleEnglish, Language::Russian, Language::Polish];

/// The windows the sweep is taken at: the three 16:9 monitors the owner
/// named, a 21:9 ultrawide, a squarer 4:3 (where the pack's rail loses
/// its words), and the 2712x1220 phone the touch layout was built for,
/// with a finger. The three 16:9 sizes lay out alike today -- the
/// interface is laid out in its own space, not in pixels -- and they are
/// here so that the day something is laid out in pixels, it is caught.
const WINDOWS: [(u32, u32, bool); 6] =
    [(1280, 720, false), (1920, 1080, false), (2560, 1440, false), (3440, 1440, false), (1024, 768, false), (2712, 1220, true)];

/// The interface sizes: both ends of the range the settings allow
/// (`ClientSettings::sanitize`, 0.5 to 4.0) and the sizes between that a
/// player actually picks. A layout that only just fits fails between the
/// ends, not at them.
const SIZES: [f32; 6] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0];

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
                problems.push(format!("{}: a button {short:.3} across at {:?}, under a finger ({FINGER_SIDE})", screen.name, piece.rect));
            }
        }
    }
    report("buttons on a phone are smaller than a finger", problems);
}

/// One thing drawn on a screen, for the all-pairs sweep: a line of text
/// (its ink) or a piece of furniture.
#[derive(Clone, Copy)]
struct Element<'a> {
    rect: Rect,
    what: Option<Furniture>,
    text: &'a str,
}

/// Whether two things on one screen may share the glass.
///
/// **Only by nesting.** A label on a button, a slot on a panel, a count
/// in the room a slot leaves (`cell_inner`), a field in a form -- one
/// holds the other. Anything else that shares space is two things drawn
/// over each other: a slot under a button, a caption across a groove, a
/// panel half over another. Text never shares with text (a line and its
/// own shadow are the same words and are skipped), and nothing is ever
/// written across a rule.
fn may_share(a: &Element, b: &Element) -> bool {
    match (a.what, b.what) {
        (None, None) => a.text.contains(b.text.trim()) || b.text.contains(a.text.trim()),
        (Some(f), None) => text_may_stand_on(f, a.rect, b.rect),
        (None, Some(f)) => text_may_stand_on(f, b.rect, a.rect),
        (Some(_), Some(_)) => a.rect == b.rect || holds(a.rect, b.rect, HAIR) || holds(b.rect, a.rect, HAIR),
    }
}

fn text_may_stand_on(what: Furniture, on: Rect, word: Rect) -> bool {
    match what {
        Furniture::Rule => false,
        Furniture::Cell => holds(cell_inner(on), word, PIXEL),
        _ => holds(on, word, 0.0),
    }
}

#[test]
fn no_two_things_on_any_screen_are_drawn_over_each_other_unless_one_holds_the_other() {
    let mut problems = Vec::new();
    for screen in every_screen() {
        // The HUD's pieces are grown about corners of their own, so their
        // recorded places say nothing about where they land together:
        // `the_hud_pieces_never_meet_and_never_leave_the_glass_at_any_size`
        // takes them as the frame draws them.
        if screen.shot == Shot::Hud {
            continue;
        }
        let mut elements: Vec<Element> = screen
            .lines
            .iter()
            .map(|line| Element { rect: ink(line), what: None, text: &line.text })
            .chain(screen.furniture.iter().map(|piece| Element { rect: piece.rect, what: Some(piece.what), text: "" }))
            .collect();
        // Sorted by left edge and swept: two things can only meet while the
        // second starts before the first ends.
        elements.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
        for (i, a) in elements.iter().enumerate() {
            for b in &elements[i + 1..] {
                if b.rect.x0 >= a.rect.x1 - HAIR {
                    break;
                }
                let slack = if a.what.is_some() && b.what.is_some() { HAIR } else { 0.0 };
                if crossing(a.rect, b.rect, slack) && !may_share(a, b) {
                    let name = |e: &Element| match e.what {
                        Some(f) => format!("a {f:?} at {:?}", e.rect),
                        None => format!("{:?}", e.text),
                    };
                    problems.push(format!("{}: {} is drawn over {}", screen.name, name(a), name(b)));
                }
            }
        }
    }
    report("pairs of things are drawn over each other", problems);
}

#[test]
fn every_control_slot_and_panel_is_on_the_glass_at_every_size() {
    // The other half of "on the glass", which the text check could not
    // say: a button whose label is shortened to fit but whose face runs
    // off the side of a 4:3 window at size four. Recorded before the
    // frame grows a screen about the middle, so the glass is shrunk by
    // the same factor instead.
    let mut problems = Vec::new();
    for screen in every_screen().iter().filter(|s| s.shot != Shot::Hud) {
        let (half_w, half_h) = (screen.aspect / screen.grow, 1.0 / screen.grow);
        let glass = Rect::new(-half_w, -half_h, half_w, half_h);
        for piece in &screen.furniture {
            if !holds(glass, piece.rect, HAIR) {
                problems.push(format!("{}: a {:?} at {:?} is off the glass", screen.name, piece.what, piece.rect));
            }
        }
    }
    report("things are off the glass", problems);
}

/// The HUD as `frame::interface` composes it, one rectangle a piece: the
/// belt grown about the bottom of the glass, the gauges about their own
/// corner, the first minute's line with the belt, the chat about the
/// bottom-left and moved where `chat::placement` moves it -- either open
/// with a long line being typed, or showing its last lines -- and on a
/// phone, while nothing is typed, every thumb control where
/// `platform::touch::Layout` puts it.
fn hud_pieces(w: u32, h: u32, scale: f32, touch: bool, typing: bool, language: Language) -> Vec<(String, Rect)> {
    use crate::ui::hotbar::{BOTTOM, GAP, MAX_SLOTS, PAD, SLOT, TOP};
    use crate::ui::widgets::{anchor, scale_about, Painter};
    let aspect = w as f32 / h as f32;
    let font = preview::font();
    let bounds = |v: &[crate::ui::hotbar::HotbarVertex]| {
        v.iter().fold(Rect::new(f32::MAX, f32::MAX, f32::MIN, f32::MIN), |r, v| {
            Rect::new(r.x0.min(v.position[0]), r.y0.min(v.position[1]), r.x1.max(v.position[0]), r.y1.max(v.position[1]))
        })
    };
    let mut pieces = Vec::new();
    crate::ui::widgets::pretend_touch(Some(touch));

    let total = (SLOT + GAP) * MAX_SLOTS as f32 - GAP;
    let belt = Rect::new(-total / 2.0 - PAD, BOTTOM - PAD, total / 2.0 + PAD, TOP);
    let belt_growth = crate::ui::hud::belt_growth(aspect, scale, touch);
    let grow_bottom =
        |r: Rect| Rect::new(r.x0 * belt_growth, -1.0 + (r.y0 + 1.0) * belt_growth, r.x1 * belt_growth, -1.0 + (r.y1 + 1.0) * belt_growth);
    pieces.push(("the belt".to_string(), grow_bottom(belt)));

    let mut v = Vec::new();
    let body = crate::ui::hud::BodyGauges { hydration: 0.15, fatigue: 0.8, ..crate::ui::hud::BodyGauges::default() };
    let mut attention = crate::ui::hud::Attention::default();
    let gauges = crate::ui::hud::build_into(
        font,
        0.2,
        false,
        0.4,
        0.15,
        body,
        &primitive_shared::inventory::Inventory::new(),
        // A staggering load, so the longest of the state rows -- a word
        // and the kilograms -- is in the sweep in every language.
        85.0,
        language,
        None,
        &mut attention,
        std::time::Instant::now(),
        aspect,
        &mut v,
    );
    scale_about(&mut v[gauges.range.clone()], gauges.anchor, gauges.growth(scale));
    if !gauges.range.is_empty() {
        pieces.push(("the gauges".to_string(), bounds(&v[gauges.range.clone()])));
    }

    let mut p = Painter::onto(font, Vec::new());
    crate::ui::hud::first_minute_line(&mut p, language.text(crate::ui::lang::Msg::StepStone));
    let mut v = p.into_vertices();
    scale_about(&mut v, anchor::BOTTOM(aspect), belt_growth);
    pieces.push(("the first minute's line".to_string(), bounds(&v)));

    let now = std::time::Instant::now();
    let mut chat = crate::ui::chat::Chat::new();
    chat.note("Ada joined the game", now);
    chat.said("Ada", false, "the copper is in the hills past the lake, under the birches by the falls", now);
    if typing {
        chat.open(now);
        for c in "on my way, bringing the flint and the long rope from the camp".chars() {
            chat.type_char(c);
        }
    }
    let mut v = Vec::new();
    chat.build_into(font, aspect, touch, language, now, &mut v);
    let (grown, shift) = crate::ui::chat::placement(aspect, scale, touch, chat.is_typing());
    scale_about(&mut v, anchor::BOTTOM_LEFT(aspect), grown);
    crate::ui::widgets::shift(&mut v, shift);
    pieces.push(("the chat".to_string(), bounds(&v)));

    // The thumbs are not drawn while a line is typed (`frame::interface`).
    if touch && !typing {
        let size = crate::platform::Size { width: w, height: h };
        let controls = crate::platform::touch::Layout::for_arranging(size, crate::settings::TouchLayout::default(), scale);
        let to_len = |pixels: f32| pixels * 2.0 / h as f32;
        for (n, placed) in controls.others_than_the_stick().into_iter().chain(std::iter::once(controls.stick)).enumerate() {
            if !placed.shown {
                continue;
            }
            let (cx, cy) = crate::ui::widgets::cursor_to_ui((placed.centre.0 as f64, placed.centre.1 as f64), (w, h), 1.0);
            let (hx, hy) = (to_len(placed.half.0), to_len(placed.half.1));
            pieces.push((format!("thumb control {n}"), Rect::new(cx - hx, cy - hy, cx + hx, cy + hy)));
        }
    }
    crate::ui::widgets::pretend_touch(None);
    pieces
}

#[test]
fn the_hud_pieces_never_meet_and_never_leave_the_glass_at_any_size() {
    let mut problems = Vec::new();
    for (w, h, touch) in WINDOWS {
        let aspect = w as f32 / h as f32;
        let glass = Rect::new(-aspect, -1.0, aspect, 1.0);
        for size in SIZES {
            for (language, typing) in LANGUAGES.into_iter().flat_map(|l| [(l, false), (l, true)]) {
                let pieces = hud_pieces(w, h, size, touch, typing, language);
                for (i, (a, ra)) in pieces.iter().enumerate() {
                    if !holds(glass, *ra, HAIR) {
                        problems.push(format!("{w}x{h} at {size} {language:?} typing={typing}: {a} is off the glass at {ra:?}"));
                    }
                    for (b, rb) in &pieces[i + 1..] {
                        if crossing(*ra, *rb, HAIR) {
                            problems.push(format!("{w}x{h} at {size} {language:?} typing={typing}: {a} {ra:?} meets {b} {rb:?}"));
                        }
                    }
                }
            }
        }
    }
    report("HUD pieces meet or leave the glass", problems);
}
