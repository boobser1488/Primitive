use super::*;
use crate::ui::lang::Language;
use crate::ui::widgets::{crossing, descender_slack, holds, Furniture, Placed, Written};
use primitive_shared::inventory::Stack;
use primitive_shared::protocol::{ContainerKind, HearthState, RackState};
use primitive_shared::types::{
    BLOCK_CHEST, BLOCK_CORPSE, BLOCK_DRYING_RACK, BLOCK_GRAIN, BLOCK_KILN_LIT,
    BLOCK_SADDLEBAGS, BLOCK_STALL, BLOCK_STONE,
};

const AT: (i32, i32, i32) = (3, 40, 5);

/// One container screen, drawn, with everything a guard needs to ask
/// about it.
struct Screen {
    what: &'static str,
    language: Language,
    touch: bool,
    panel: Rect,
    controls: Vec<(&'static str, Rect)>,
    lines: Vec<Written>,
    furniture: Vec<Placed>,
}

impl Screen {
    fn where_(&self) -> String {
        format!(
            "{}/{:?}/{}",
            self.what,
            self.language,
            if self.touch { "phone" } else { "desktop" }
        )
    }

    fn of(&self, kind: Furniture) -> impl Iterator<Item = Rect> + '_ {
        self.furniture.iter().filter(move |p| p.what == kind).map(|p| p.rect)
    }
}

/// A pack with something in every kind of slot, so the counts, the
/// captions and the readout all have something to say.
fn a_pack() -> Inventory {
    let mut pack = Inventory::new();
    for slot in 0..primitive_shared::inventory::SLOTS {
        pack.put_in_slot(slot, Stack::new(BLOCK_STONE, 128));
    }
    pack
}

/// Every container screen there is, in every language, on both kinds
/// of pointer.
///
/// **The list is written out rather than derived from
/// `ContainerKind`**, because two of the layouts are not kinds at all
/// -- a body is a chest whose contents are sixty long, and a jug is
/// opened out of the pack with no server in it -- and those two are
/// precisely the ones a loop over the enum would have missed.
fn every_container_drawn() -> Vec<Screen> {
    let pack = a_pack();
    let mut out = Vec::new();
    for touch in [false, true] {
        crate::ui::widgets::with_touch(touch, || {
            for &language in Language::ALL {
                for (what, screen) in every_container() {
                    let layout = screen.layout();
                    let ((_, lines), furniture) =
                        crate::ui::widgets::while_recording_furniture(|| {
                            crate::ui::widgets::while_recording_text(|| {
                                // **With the skin on**, because the
                                // lip a count has to stay off is the
                                // picture's.
                                crate::ui::widgets::with_skin(1, || {
                                    let mut v = Vec::new();
                                    screen.build_into(
                                        FontAtlas::for_test(),
                                        &FaceLayers::empty_for_test(),
                                        &pack,
                                        language,
                                        &mut v,
                                    );
                                })
                            })
                        });
                    assert!(!lines.is_empty(), "{what}/{language:?} wrote nothing at all");
                    out.push(Screen {
                        what,
                        language,
                        touch,
                        panel: panel_rect(layout),
                        controls: controls_of(layout, screen.stall().is_some_and(|v| v.yours)),
                        lines,
                        furniture,
                    });
                }
            }
        });
    }
    out
}

/// Every control on a container screen of this shape.
fn controls_of(layout: Layout, yours: bool) -> Vec<(&'static str, Rect)> {
    let mut controls: Vec<(&'static str, Rect)> = Vec::new();
    if layout.grid() {
        controls.push(("take all", bulk_button_rect(false)));
        controls.push(("tidy pile", sort_button_rect()));
        controls.push(("store all", bulk_button_rect(true)));
    }
    if matches!(layout, Layout::Body { .. }) {
        controls.push(("body tab", page_tab_rect(false)));
        controls.push(("rucksack tab", page_tab_rect(true)));
    }
    if layout == Layout::Stall {
        for control in stall_controls(yours) {
            controls.push(("stall control", stall_control_rect(control)));
        }
    }
    controls
}

/// The seven screens, each in the state worth looking at.
fn every_container() -> Vec<(&'static str, ChestScreen)> {
    let mut screens: Vec<(&'static str, ChestScreen)> = Vec::new();

    let mut chest = ChestScreen::new();
    let mut store = Inventory::chest();
    for slot in 0..primitive_shared::inventory::CHEST_SLOTS {
        store.put_in_slot(slot, Stack::new(BLOCK_STONE, 128));
    }
    chest.show(AT, store.clone(), Some(BLOCK_CHEST), ContainerKind::Chest, None, None);
    screens.push(("chest", chest));

    let mut bags = ChestScreen::new();
    bags.show(AT, store, Some(BLOCK_SADDLEBAGS), ContainerKind::Saddlebags, None, None);
    screens.push(("bags", bags));

    let mut hearth = ChestScreen::new();
    let mut fired = Inventory::chest();
    for slot in 0..primitive_shared::hearth::USED_SLOTS.min(fired.slots().len()) {
        fired.put_in_slot(slot, Stack::new(BLOCK_STONE, 9));
    }
    hearth.show(
        AT,
        fired,
        Some(BLOCK_KILN_LIT),
        ContainerKind::Hearth(primitive_shared::hearth::Kind::Kiln),
        // Climbing towards the heat a pour needs, so the gauge, its
        // line and the colour word are all on the screen at once --
        // three pieces of text within a hundredth of each other, and
        // the place a longer language runs out of room.
        Some(HearthState {
            fuel_left: 74.0,
            progress: 0.42,
            degrees: 1180.0,
            needs: primitive_shared::hearth::COPPER_MELTS_C,
            wet: false,
        }),
        None,
    );
    screens.push(("hearth", hearth));

    // **The rack stopped by weather**, which is the longest line any
    // of these screens carries in any language.
    let mut rack = ChestScreen::new();
    let mut frames = Inventory::chest();
    frames.put_in_slot(primitive_shared::rack::HIDE_SLOT, Stack::new(BLOCK_STONE, 1));
    rack.show(
        AT,
        frames,
        Some(BLOCK_DRYING_RACK),
        ContainerKind::Rack,
        None,
        Some(RackState { progress: 0.38, rate: 0.0, wet: true, near_fire: false }),
    );
    screens.push(("rack", rack));

    // A jug looked into in the hand: no server in it at all.
    let mut jugged = a_pack();
    jugged.take_slot(9);
    jugged.put_in_slot(9, primitive_shared::inventory::filled_jug(BLOCK_GRAIN, 11));
    let mut jug = ChestScreen::new();
    jug.show_held_vessel(9, &jugged);
    screens.push(("jug", jug));

    // A dead player's body, on each of its two pages.
    for (name, rucksack) in [("body", false), ("body rucksack", true)] {
        let mut contents = Inventory::body(true);
        for slot in 0..primitive_shared::inventory::CHEST_SLOTS {
            contents.put_in_slot(slot, Stack::new(BLOCK_STONE, 128));
        }
        for offset in [0, 3, 11, 19] {
            contents.put_in_slot(
                primitive_shared::inventory::CORPSE_COMPARTMENT.start + offset,
                Stack::new(BLOCK_STONE, 20 + offset as u32),
            );
        }
        let mut body = ChestScreen::new();
        body.show(AT, contents, Some(BLOCK_CORPSE), ContainerKind::Chest, None, None);
        if rucksack {
            let tab = page_tab_rect(true);
            body.set_cursor(Some((tab.centre_x(), tab.centre_y())));
            let _ = body.click(&a_pack(), Button::Left, false, false);
        }
        screens.push((name, body));
    }

    // A stall, seen by its owner -- who gets the price steppers, so
    // this is the crowded one -- and by a buyer.
    for (name, yours) in [("stall (owner)", true), ("stall (buyer)", false)] {
        let mut stall = ChestScreen::new();
        stall.show_stall(StallView {
            at: AT,
            owner: "wwwwwwwwwwwwwwwwwwwwwwww".to_string(),
            yours,
            offers: vec![
                Some(Offer {
                    give: primitive_shared::types::BLOCK_FLINT,
                    give_count: 4,
                    take: primitive_shared::types::BLOCK_HIDE,
                    take_count: 1,
                }),
                None,
                None,
            ],
        });
        let mut counter = Inventory::chest();
        counter.add_within(primitive_shared::stall::STOCK, primitive_shared::types::BLOCK_FLINT, 12);
        counter.add_within(primitive_shared::stall::TAKINGS, primitive_shared::types::BLOCK_HIDE, 2);
        stall.show(AT, counter, Some(BLOCK_STALL), ContainerKind::Stall, None, None);
        screens.push((name, stall));
    }

    screens
}

/// **No line of text on a container screen is drawn over the rule
/// under its own title.**
///
/// The watchdog for the bug the player reported on the pack, which
/// was never the pack's: `panel_header` centred a title in a band
/// whose floor is a scored line four texels thick, and every one of
/// these screens had a band too shallow to leave the line anywhere
/// else to be. `CHEST` and `KILN` sat on their rules. See
/// `widgets::title_band()`.
#[test]
fn no_container_writes_a_line_over_a_scored_rule() {
    let mut seen = 0;
    for screen in every_container_drawn() {
        for rule in screen.of(Furniture::Rule) {
            seen += 1;
            for line in &screen.lines {
                let ink = Rect::new(
                    line.rect.x0,
                    line.rect.y0 + descender_slack(line.scale),
                    line.rect.x1,
                    line.rect.y1,
                );
                assert!(
                    !crossing(ink, rule, widgets::PIXEL * 0.25),
                    "{}: the rule at {rule:?} is drawn through {:?} at {:?}",
                    screen.where_(),
                    line.text,
                    line.rect,
                );
            }
        }
    }
    assert!(seen > 0, "the recorder saw no rule on any container screen");
}

/// **Nothing on a container screen is drawn outside its panel.**
#[test]
fn nothing_on_a_container_is_drawn_outside_the_panel() {
    for screen in every_container_drawn() {
        let panel = screen.panel;
        let inside = Rect::new(
            panel.x0 + widgets::PANEL_BORDER,
            panel.y0 + widgets::PANEL_BORDER,
            panel.x1 - widgets::PANEL_BORDER,
            panel.y1 - widgets::PANEL_BORDER,
        );
        for line in &screen.lines {
            let ink = Rect::new(
                line.rect.x0,
                line.rect.y0 + descender_slack(line.scale),
                line.rect.x1,
                line.rect.y1,
            );
            assert!(
                holds(inside, ink, widgets::PIXEL * 0.5),
                "{}: {:?} at {:?} is drawn outside the panel {inside:?}",
                screen.where_(),
                line.text,
                line.rect,
            );
        }
        for (name, control) in &screen.controls {
            assert!(
                holds(inside, *control, 1e-4),
                "{}: {name} at {control:?} is drawn outside the panel {inside:?}",
                screen.where_(),
            );
        }
        for cell in screen.of(Furniture::Cell) {
            assert!(
                holds(inside, cell, 1e-4),
                "{}: a cell at {cell:?} is drawn outside the panel {inside:?}",
                screen.where_(),
            );
        }
    }
}

/// **No two controls on a container screen stand on each other, on a
/// cell, or on a scored rule.**
#[test]
fn no_control_on_a_container_is_drawn_over_anything_else() {
    for screen in every_container_drawn() {
        for (i, (name, a)) in screen.controls.iter().enumerate() {
            for (other, b) in &screen.controls[i + 1..] {
                assert!(
                    !crossing(*a, *b, 1e-4),
                    "{}: {name} at {a:?} is drawn over {other} at {b:?}",
                    screen.where_(),
                );
            }
            for cell in screen.of(Furniture::Cell) {
                // **A square that *is* the control is not a control
                // over a square.** A stall's price is a picture of
                // the thing being asked for and you press the
                // picture (`StallControl::Give`/`Take`), so its
                // rectangle is the cell's rectangle exactly. What
                // this guard is about is a *button* laid over a
                // square somebody is meant to be able to click.
                if holds(cell, *a, 1e-4) && holds(*a, cell, 1e-4) {
                    continue;
                }
                assert!(
                    !crossing(*a, cell, 1e-4),
                    "{}: {name} at {a:?} covers the cell at {cell:?}",
                    screen.where_(),
                );
            }
            for rule in screen.of(Furniture::Rule) {
                assert!(
                    !crossing(*a, rule, 1e-4),
                    "{}: {name} at {a:?} stands on the rule at {rule:?}",
                    screen.where_(),
                );
            }
        }
    }
}

/// **No two lines of text on a container screen are drawn over each
/// other**, and no line straddles the lip of a cell.
///
/// The pack's two guards, said once for the other seven screens. The
/// shadow exception is the pack's: a line drawn twice at the same
/// place is one line as far as a reader is concerned.
#[test]
fn no_container_writes_two_lines_over_each_other_or_onto_a_lip() {
    for screen in every_container_drawn() {
        for (i, a) in screen.lines.iter().enumerate() {
            for b in &screen.lines[i + 1..] {
                if a.text == b.text {
                    continue;
                }
                assert!(
                    !crossing(a.rect, b.rect, widgets::PIXEL * 1.5),
                    "{}: {:?} is drawn over {:?}",
                    screen.where_(),
                    a.text,
                    b.text,
                );
            }
        }
        for cell in screen.of(Furniture::Cell) {
            let inner = widgets::cell_inner(cell);
            for line in &screen.lines {
                if !crossing(line.rect, cell, 0.0) {
                    continue;
                }
                let down = descender_slack(line.scale);
                let across = widgets::PIXEL * 0.1;
                let inside = line.rect.x0 >= inner.x0 - across
                    && line.rect.x1 <= inner.x1 + across
                    && line.rect.y0 >= inner.y0 - down
                    && line.rect.y1 <= inner.y1 + across;
                assert!(
                    inside,
                    "{}: {:?} at {:?} is on the edge of the cell {cell:?} \
                     (its floor is {inner:?})",
                    screen.where_(),
                    line.text,
                    line.rect,
                );
            }
        }
    }
}

/// **Every header band on a container screen holds its title.**
///
/// The arithmetic behind the two guards above, asserted where it can
/// be read: a band shallower than [`widgets::title_band()`] has no
/// room above its rule for a line of text, and `panel_header` will
/// then put the title as high as it can and let the rule come up
/// through it.
#[test]
fn a_header_band_is_deep_enough_for_the_title_in_it() {
    assert!(
        header_height() >= widgets::title_band() - 1e-6,
        "a container's header band is {} deep against a title that needs {}",
        header_height(),
        widgets::title_band(),
    );
}
