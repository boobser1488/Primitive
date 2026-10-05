use super::*;
use primitive_shared::protocol::ContainerKind;
use primitive_shared::types::{BLOCK_CHEST, BLOCK_STONE};

fn opened_at(cursor: (f32, f32)) -> ChestScreen {
    let mut screen = ChestScreen::new();
    screen.show((0, 0, 0), Inventory::new(), Some(BLOCK_CHEST), ContainerKind::Chest, None, None);
    screen.set_cursor(Some(cursor));
    screen
}

/// A screen with roles, opened at the same cell.
fn opened_with_roles(kind: ContainerKind, cursor: (f32, f32)) -> ChestScreen {
    let mut screen = ChestScreen::new();
    screen.show((0, 0, 0), Inventory::new(), None, kind, None, None);
    screen.set_cursor(Some(cursor));
    screen
}

#[test]
fn a_screen_without_the_bulk_buttons_has_no_invisible_ones() {
    // **The bug this is here for.** The two rectangles were
    // hit-tested whatever was open, and only *drawn* for a chest --
    // so at a hearth or a rack there were two live buttons in the
    // empty band over the pack with nothing on them, and a click on
    // apparently nothing shovelled the pack into the fire.
    let pack = {
        let mut inventory = Inventory::new();
        inventory.add(BLOCK_STONE, 12);
        inventory
    };
    for kind in [
        ContainerKind::Hearth(primitive_shared::hearth::Kind::Kiln),
        ContainerKind::Rack,
    ] {
        for to_chest in [true, false] {
            let rect = bulk_button_rect(to_chest);
            let mut screen =
                opened_with_roles(kind, (rect.centre_x(), rect.centre_y()));
            assert_eq!(
                screen.click(&pack, Button::Left, false, false),
                None,
                "{kind:?} answered a click on a button it does not draw"
            );
        }
    }
}

#[test]
fn the_two_buttons_move_things_in_opposite_directions() {
    let pack = {
        let mut inventory = Inventory::new();
        inventory.add(BLOCK_STONE, 12);
        inventory
    };
    for to_chest in [true, false] {
        let rect = bulk_button_rect(to_chest);
        let mut screen = opened_at((rect.centre_x(), rect.centre_y()));
        assert_eq!(
            screen.click(&pack, Button::Left, false, false),
            Some(Intent::BulkMove { to_chest })
        );
    }
}

#[test]
fn the_buttons_sit_between_the_grids_and_on_no_slot() {
    // They are hit-tested before the slots, so a button over a slot
    // would make that slot unreachable.
    //
    // The tidy button is in this list now: it used to live in the
    // title bar, where nothing could collide with it, and moving it
    // down between the grids is exactly the change that makes this
    // assertion worth having.
    for rect in [bulk_button_rect(true), bulk_button_rect(false), sort_button_rect()] {
        for side in [Side::Chest, Side::Pack] {
            for slot in 0..SLOTS {
                let s = slot_rect(side, slot);
                let overlaps =
                    s.x0 < rect.x1 && s.x1 > rect.x0 && s.y0 < rect.y1 && s.y1 > rect.y0;
                assert!(!overlaps, "a bar button covers {side:?} slot {slot}");
            }
        }
        let panel = panel_rect(Layout::Chest);
        assert!(
            rect.x0 >= panel.x0 && rect.x1 <= panel.x1,
            "a bar button hangs off the panel"
        );
        assert!(rect.y0 >= panel.y0 && rect.y1 <= panel.y1);
        let bar = action_bar_rect();
        assert!(
            rect.x0 >= bar.x0 && rect.x1 <= bar.x1 && rect.y0 >= bar.y0 && rect.y1 <= bar.y1,
            "a button stands outside the groove it is drawn in",
        );
    }
    // ...and the three of them do not stand on each other.
    let bar_buttons = [bulk_button_rect(false), sort_button_rect(), bulk_button_rect(true)];
    for (n, a) in bar_buttons.iter().enumerate() {
        for b in &bar_buttons[n + 1..] {
            assert!(
                a.x1 <= b.x0 || b.x1 <= a.x0,
                "two buttons in the action bar share a column",
            );
        }
    }
}

/// Every control on a container screen can be hit with a thumb.
///
/// **The measurement this is here for**, taken on the phone the
/// complaint came from -- 2712 by 1220 held sideways, interface size
/// 1.65, where one unit of the interface is 610 device pixels and a
/// finger is 91 of them:
///
/// ```text
/// X            48 px      TIDY PILE    35 px
/// TAKE ALL     36 px      STORE ALL    36 px
/// ```
///
/// Every one of them under half a finger, on the screen a player
/// opens *in order to move forty things*, and the way out among
/// them.
///
/// Asserted twice, and the second one is the one that matters. The
/// phone above is a phone; the *floor* is `Layout::fit`, which never
/// returns less than 1.0, so a control authored at
/// `widgets::FINGER_SIDE` is a finger at every interface size a
/// player can choose. Checking only the reported device would have
/// let the whole thing come apart again the moment somebody dragged
/// the setting down.
#[test]
fn every_control_on_a_container_is_at_least_a_finger_under_a_thumb() {
    widgets::as_a_phone(|| {
        let phone = widgets::Layout::for_screen(2712.0 / 1220.0, 1.65);
        // Floating subtraction on the way out of a `Rect`, so a
        // control sized at exactly a finger is not failed by its own
        // last bit.
        const SLACK: f32 = 1e-4;
        for kind in [
            ContainerKind::Chest,
            ContainerKind::Hearth(primitive_shared::hearth::Kind::Kiln),
            ContainerKind::Rack,
        ] {
            let layout = Layout::of(kind);
            let panel = panel_rect(layout);
            let drawn = phone.no_more_than(widgets::screen_growth(phone), extent_for(layout));
            // The way out is not in this list any more, and that
            // is the point of it not being here: leaving is a tap
            // anywhere off the panel, which is the largest target
            // on the screen by a wide margin.
            let _ = panel;
            let mut controls: Vec<(&str, Rect)> = Vec::new();
            if layout == Layout::Chest {
                controls.push(("take all", bulk_button_rect(false)));
                controls.push(("store all", bulk_button_rect(true)));
                controls.push(("tidy pile", sort_button_rect()));
            }
            for (name, rect) in controls {
                for (way, side) in [("across", rect.width()), ("down", rect.height())] {
                    assert!(
                        side >= widgets::FINGER_SIDE - SLACK,
                        "{kind:?}: {name} is {side:.3} {way} as authored, \
                         under a finger of {:.3} -- and a screen is never \
                         drawn smaller than it is authored",
                        widgets::FINGER_SIDE,
                    );
                    assert!(
                        side * drawn >= widgets::FINGER_SIDE - SLACK,
                        "{kind:?}: {name} is {:.0} device pixels {way} on the \
                         phone this was measured on, against a finger of 91",
                        side * drawn * 610.0,
                    );
                }
            }
        }
    });
}

/// A caption belongs to the rows under it, on both halves.
///
/// The screen used to write STORED and CARRIED above their grids and
/// BELT below its strip, which left a player scanning it unable to
/// tell by looking whether a word was a heading or a footnote. BELT
/// is gone; this holds the other two to one rule.
#[test]
fn every_caption_on_a_chest_is_above_the_rows_it_names() {
    for side in [Side::Chest, Side::Pack] {
        let top_row = slot_rect(side, HOTBAR_SLOTS);
        let caption = caption_top(side);
        // `caption_top` is the top of the line and the glyphs hang
        // down from it, so clearing the row means the *bottom* of
        // the line clears it.
        let bottom = caption - widgets::cell_height(widgets::size::caption());
        assert!(
            bottom >= top_row.y1,
            "{side:?}: the caption reaches down to {bottom:.3}, into a row \
             whose top is {:.3}",
            top_row.y1,
        );
        // ...and it is inside the tray it names, not floating over
        // the stone above it.
        let tray = match side {
            Side::Chest => chest_tray(),
            Side::Pack => pack_tray(),
        };
        assert!(
            caption <= tray.y1,
            "{side:?}: the caption is written above its own tray",
        );
    }
}

/// Everything the line under a hearth's fire can say in one language,
/// found by asking `hearth_status` across every kind of fire: lit or
/// out, at the start of every heat colour, wanting every heat colour,
/// wet or dry, working or not, with supper in the tray or without.
fn every_hearth_status(language: Language) -> Vec<String> {
    use primitive_shared::hearth::{Glow, OUTPUT_SLOTS};
    use primitive_shared::protocol::HearthState;
    let heats: Vec<f32> = std::iter::once(0.0)
        .chain(Glow::ALL.iter().skip(1).map(|glow| glow.starts_at() + 0.5))
        .collect();
    let mut supper = Inventory::new();
    supper.put_in_slot(
        OUTPUT_SLOTS.start,
        primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_COOKED_MEAT, 2),
    );
    let trays = [Inventory::new(), supper];
    let mut said = Vec::new();
    for fuel_left in [0.0, 60.0] {
        for &degrees in &heats {
            for &needs in &heats {
                for wet in [false, true] {
                    for progress in [0.0, 0.5] {
                        for tray in &trays {
                            let fire = HearthState { fuel_left, progress, degrees, needs, wet };
                            let (text, _) = hearth_status(fire, tray, language);
                            if !said.contains(&text) {
                                said.push(text);
                            }
                        }
                    }
                }
            }
        }
    }
    said
}

#[test]
fn the_heat_readout_stays_in_its_column_and_covers_no_slot_in_any_language() {
    // The heat's words sit in the one stretch of the fuel row nothing
    // else uses -- see `heat_rect` for the label that ruled out the row
    // above. Every colour word, in every language, has to fit it.
    use primitive_shared::hearth::{Glow, USED_SLOTS};
    let overlaps = |a: Rect, b: Rect| a.x0 < b.x1 && a.x1 > b.x0 && a.y0 < b.y1 && a.y1 > b.y0;
    let heat = heat_rect();
    let slots: Vec<(usize, Rect)> = (0..USED_SLOTS)
        .filter_map(|slot| hearth_slot_rect(slot).map(|rect| (slot, rect)))
        .collect();
    for &(slot, rect) in &slots {
        assert!(!overlaps(heat, rect), "the heat gauge covers hearth slot {slot}");
    }
    assert!(!overlaps(heat, flame_rect()), "the two gauges overlap");
    for language in Language::ALL {
        // Each line measured at the size it is actually drawn at:
        // the caption is fixed and the colour word fits itself to
        // the column (`heat_word_scale`).
        let mut lines = vec![(
            language.text(Msg::HearthHeat),
            heat_label_top(),
            widgets::size::caption(),
        )];
        for glow in Glow::ALL {
            let word = language.text(glow_msg(glow));
            lines.push((word, heat_word_top(), heat_word_scale(word)));
        }
        for (text, top, scale) in lines {
            let line = Rect::new(
                heat.x0,
                top - widgets::cell_height(scale),
                heat.x0 + widgets::ink_width(text, scale),
                top,
            );
            assert!(
                line.x1 <= heat.x1,
                "{language:?}: \"{text}\" runs out of the heat's column"
            );
            assert!(!overlaps(line, heat), "{language:?}: \"{text}\" is written on the gauge");
            assert!(
                !overlaps(line, progress_rect()),
                "{language:?}: \"{text}\" is written on the arrow"
            );
            for &(slot, rect) in &slots {
                assert!(
                    !overlaps(line, rect),
                    "{language:?}: \"{text}\" covers hearth slot {slot}"
                );
            }
        }
    }
}

#[test]
fn every_hearth_slot_is_clicked_where_it_is_drawn() {
    // The ash slot is new, and a slot that is drawn and cannot be
    // clicked is ash nobody can take out.
    use primitive_shared::hearth::USED_SLOTS;
    for slot in 0..USED_SLOTS {
        let rect = hearth_slot_rect(slot)
            .unwrap_or_else(|| panic!("hearth slot {slot} is used and never drawn"));
        assert_eq!(
            slot_at((rect.centre_x(), rect.centre_y()), Layout::Hearth),
            Some((Side::Chest, slot)),
            "hearth slot {slot} is drawn somewhere a click does not find it"
        );
    }
}

#[test]
fn the_line_under_the_fire_names_the_first_thing_to_do() {
    use primitive_shared::hearth::{COPPER_MELTS_C, OUTPUT_SLOTS};
    use primitive_shared::protocol::HearthState;
    let language = Language::English;
    let fire = |fuel_left: f32, degrees: f32, needs: f32, wet: bool, progress: f32| HearthState {
        fuel_left,
        progress,
        degrees,
        needs,
        wet,
    };
    let empty = Inventory::new();
    let mut supper = Inventory::new();
    supper.put_in_slot(
        OUTPUT_SLOTS.start,
        primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_COOKED_MEAT, 2),
    );
    let says = |state: HearthState, tray: &Inventory| hearth_status(state, tray, language).0;
    let text = |msg: Msg| language.text(msg).to_string();

    assert_eq!(says(fire(0.0, 0.0, 0.0, false, 0.0), &empty), text(Msg::HearthUnlit));
    // Losing supper beats the rain that is also falling.
    assert_eq!(says(fire(60.0, 1000.0, 0.0, true, 0.0), &supper), text(Msg::HearthCharring));
    // The rain is named before the heat it is taking away.
    assert_eq!(
        says(fire(60.0, 500.0, COPPER_MELTS_C, true, 0.0), &empty),
        text(Msg::HearthRained)
    );
    // Too cool, and for what: copper wants orange.
    assert_eq!(
        says(fire(60.0, 500.0, COPPER_MELTS_C, false, 0.0), &empty),
        format!("{} {}", text(Msg::HearthTooCool), text(Msg::GlowOrange))
    );
    // Out and coasting: light it, rather than feed it something hotter.
    assert_eq!(
        says(fire(0.0, 500.0, COPPER_MELTS_C, false, 0.0), &empty),
        text(Msg::HearthCooling)
    );
    // Out, and still hot enough for what it is doing: that is work.
    assert_eq!(says(fire(0.0, 500.0, 200.0, false, 0.3), &empty), text(Msg::HearthWorking));
    assert_eq!(says(fire(60.0, 650.0, 0.0, false, 0.0), &empty), text(Msg::HearthIdle));
}

/// The line under a hearth's fire, saying what it is doing, never
/// lands on top of a slot -- in any language.
///
/// **The bug this is here for.** The line used to be centred on the
/// arrow between the ingredients and the results rather than on the
/// panel, in a margin with no row of its own -- see the note on
/// [`hearth_height`]. `HearthUnlit` in English, "not burning --
/// strike it with flint", fit that margin by luck; the Russian,
/// "не горит -- подожгите кремнём", is wider than the gap it was
/// squeezed into and was drawn straight over the bottom-left
/// ingredient slot. Walking every language and every reason the
/// line has to say is what `caption_top`'s own test does for the
/// two grids; this holds the hearth to the same rule.
#[test]
fn the_hearth_status_line_never_covers_a_slot_however_long_the_words_are() {
    use primitive_shared::hearth::USED_SLOTS;
    let scale_note = widgets::size::note();
    let slots: Vec<Rect> = (0..USED_SLOTS).filter_map(hearth_slot_rect).collect();
    assert!(!slots.is_empty(), "a hearth with no slots at all");
    let top = hearth_status_y();
    for language in Language::ALL {
        // **Every line `hearth_status` can say**, found by asking it
        // across every kind of fire rather than by listing messages
        // here: the list used to be three words long, and the first
        // reason added after it -- "not hot enough, needs:" with a
        // colour glued on -- is the longest thing the line says.
        for text in every_hearth_status(*language) {
            let text = text.as_str();
            let half = widgets::ink_width(text, scale_note) / 2.0;
            let line = Rect::new(-half, top - widgets::cell_height(scale_note), half, top);
            for (slot, rect) in slots.iter().enumerate() {
                let overlaps = line.x0 < rect.x1
                    && line.x1 > rect.x0
                    && line.y0 < rect.y1
                    && line.y1 > rect.y0;
                assert!(
                    !overlaps,
                    "{language:?}: \"{text}\" covers hearth slot {slot}",
                );
            }
        }
    }
}

/// The two grids sit in two trays, and the trays do not touch.
///
/// What the trays are for is the one question this screen asks --
/// which side -- so a tray that reached into the other grid, or two
/// that met in the middle, would be worse than none.
#[test]
fn each_half_of_a_chest_has_its_own_tray() {
    let panel = panel_rect(Layout::Chest);
    for (side, tray) in [(Side::Chest, chest_tray()), (Side::Pack, pack_tray())] {
        for slot in 0..SLOTS {
            let cell = slot_rect(side, slot);
            assert!(
                cell.x0 >= tray.x0
                    && cell.x1 <= tray.x1
                    && cell.y0 >= tray.y0
                    && cell.y1 <= tray.y1,
                "{side:?} slot {slot} hangs out of its own tray",
            );
        }
        for slot in 0..SLOTS {
            let other = match side {
                Side::Chest => Side::Pack,
                Side::Pack => Side::Chest,
            };
            let cell = slot_rect(other, slot);
            assert!(
                cell.y0 > tray.y1 || cell.y1 < tray.y0,
                "the {side:?} tray reaches into {other:?} slot {slot}",
            );
        }
        assert!(
            tray.x0 >= panel.x0 && tray.x1 <= panel.x1 && tray.y0 >= panel.y0,
            "the {side:?} tray hangs off the panel",
        );
    }
    // The action bar is the line between them, so it lies in the
    // gap and touches neither.
    let bar = action_bar_rect();
    assert!(bar.y1 < chest_tray().y0, "the action bar overlaps the chest's tray");
    assert!(bar.y0 > pack_tray().y1, "the action bar overlaps the pack's tray");
}

#[test]
fn a_working_half_stands_in_a_tray_of_its_own_clear_of_the_pack() {
    for (name, layout) in [("hearth", Layout::Hearth), ("rack", Layout::Rack), ("jug", Layout::Vessel)] {
        let tray = work_tray(layout).expect("a working half has a tray");
        let panel = panel_rect(layout);
        assert!(
            tray.x0 >= panel.x0 && tray.x1 <= panel.x1 && tray.y0 >= panel.y0 && tray.y1 <= panel.y1,
            "the {name}'s tray hangs off its panel",
        );
        // The same sides as the pack's tray, so the two halves line up.
        assert!(
            (tray.x0 - pack_tray().x0).abs() < 1e-5 && (tray.x1 - pack_tray().x1).abs() < 1e-5,
            "the {name}'s tray and the pack's under it have different sides",
        );
        assert!(tray.y0 > pack_tray().y1, "the {name}'s tray runs into the pack's");
        let cells: Vec<Rect> = (0..SLOTS)
            .filter_map(|slot| match layout {
                Layout::Hearth => hearth_slot_rect(slot),
                Layout::Rack => rack_slot_rect(slot),
                _ => vessel_slot_rect(slot),
            })
            .collect();
        assert!(!cells.is_empty(), "the {name} has no slots to hold");
        for cell in cells {
            assert!(
                cell.x0 >= tray.x0 && cell.x1 <= tray.x1 && cell.y0 >= tray.y0 && cell.y1 <= tray.y1,
                "a slot of the {name} hangs out of its own tray at {cell:?}",
            );
        }
    }
    assert!(work_tray(Layout::Chest).is_none(), "a chest already has its two trays");
}

#[test]
fn no_word_on_a_hearth_or_a_rack_runs_off_its_panel_in_any_language() {
    // The captions over the results hang from the right now; before
    // they did, the plain English one ran out through the panel's side.
    use primitive_shared::protocol::{HearthState, RackState};
    for (index, language) in Language::ALL.iter().copied().enumerate() {
        for (kind, fire, weather) in [
            (
                ContainerKind::Hearth(primitive_shared::hearth::Kind::Kiln),
                Some(HearthState { fuel_left: 60.0, progress: 0.5, degrees: 900.0, needs: 1100.0, wet: false }),
                None,
            ),
            (ContainerKind::Rack, None, Some(RackState { progress: 0.4, rate: 0.0, wet: true, near_fire: false })),
        ] {
            let mut screen = ChestScreen::new();
            screen.show((0, 0, 0), Inventory::new(), None, kind, fire, weather);
            let panel = panel_rect(Layout::of(kind));
            let vertices = screen.build(
                crate::engine::texture::FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &Inventory::new(),
                language,
            );
            let slack = widgets::SHADOW_OFFSET + 0.001;
            for vertex in &vertices {
                let [x, y] = vertex.position;
                if x.abs() > 4.0 {
                    continue; // the scrim
                }
                assert!(
                    x >= panel.x0 - 0.001 && x <= panel.x1 + slack && y >= panel.y0 - slack && y <= panel.y1 + 0.001,
                    "language {index}: something is drawn at ({x:.3}, {y:.3}), off a panel of \
                     {:.3}..{:.3} by {:.3}..{:.3}",
                    panel.x0,
                    panel.x1,
                    panel.y0,
                    panel.y1,
                );
            }
        }
    }
}

#[test]
fn a_bulk_click_puts_down_whatever_was_in_hand() {
    // Two gestures at once is one gesture too many: the held stack
    // is the one the player is thinking about, and sweeping it into
    // the chest with everything else is not what they asked for.
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 4);
    let first = slot_rect(Side::Pack, 0);
    let mut screen = opened_at((first.centre_x(), first.centre_y()));
    screen.click(&pack, Button::Left, false, false);
    assert!(screen.held().is_some(), "nothing was picked up to begin with");

    let button = bulk_button_rect(true);
    screen.set_cursor(Some((button.centre_x(), button.centre_y())));
    assert_eq!(
        screen.click(&pack, Button::Left, false, false),
        Some(Intent::BulkMove { to_chest: true })
    );
    assert_eq!(screen.held(), None, "the held stack was dragged along");
}
