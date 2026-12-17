use primitive_shared::protocol::ContainerKind;

/// Every container screen can be got out of by tapping it.
///
/// **The bug this exists for trapped the player.** A chest, a
/// hearth and a rack are closed with Escape or the inventory key,
/// and a phone has neither: the key is a button on the glass, and
/// an open screen owns the glass -- so the button that opened the
/// screen is the one thing that cannot close it. Tapping a chest on
/// a phone meant killing the app to get out of it.
///
/// All three layouts, because the hearth and the rack draw neither
/// the tidy button nor the bulk buttons, and a way out that only
/// exists on the screen that already had the most furniture is the
/// way this would come back.
#[test]
fn every_container_screen_can_be_closed_by_tapping_it() {
    // **The way out, now that there is no button for it.** The `X`
    // in the header band was removed because it was a third way of
    // saying what Escape, the inventory key and the whole of the
    // rest of the glass already said -- and on a phone it was the
    // smallest of the four. What is left has to work on every
    // container, or a player is inside a kiln until they kill the
    // app.
    for kind in [
        ContainerKind::Chest,
        ContainerKind::Hearth(primitive_shared::hearth::Kind::Kiln),
        ContainerKind::Rack,
    ] {
        let mut screen = ChestScreen::new();
        let block = primitive_shared::types::BLOCK_CHEST;
        screen.show((0, 0, 0), Inventory::new(), Some(block), kind, None, None);

        let panel = panel_rect(Layout::of(kind));
        // Just outside the panel's own corner: the nearest a tap
        // can be to the screen and still be off it.
        let beside = (panel.x0 - 0.02, panel.centre_y());
        screen.set_cursor(Some(beside));
        assert_eq!(
            screen.click(&Inventory::new(), Button::Left, false, false),
            Some(Intent::Close),
            "{kind:?} could not be closed by tapping beside it",
        );
    }
}

/// Tapping beside the panel closes it -- unless something is held.
///
/// The second way out, and the one a thumb can actually hit: the
/// `X` in the header is about 24 device-independent pixels because
/// the header band is not tall enough for the 44 a finger is
/// usually given, so the large target is the rest of the screen.
///
/// The exception is what stops it being annoying. A player holding
/// a stack who taps beside the panel has almost always missed a
/// slot, and closing on that would put the screen away and appear
/// to swallow what they were carrying.
#[test]
fn tapping_beside_a_container_closes_it_but_only_with_empty_hands() {
    let mut contents = Inventory::new();
    contents.add(primitive_shared::types::BLOCK_COBBLESTONE, 64);
    let mut screen = ChestScreen::new();
    screen.show(
        (0, 0, 0),
        contents,
        Some(primitive_shared::types::BLOCK_CHEST),
        ContainerKind::Chest,
        None,
        None,
    );

    // Well outside any panel this screen draws.
    let outside = (5.0, 5.0);

    // With a stack in hand: put it back, stay open.
    let slot = chest_slot_rect(Side::Chest, 0);
    screen.set_cursor(Some((slot.centre_x(), slot.centre_y())));
    let _ = screen.click(&Inventory::new(), Button::Left, false, false);
    assert!(screen.held().is_some(), "nothing was picked up to test with");
    screen.set_cursor(Some(outside));
    assert_eq!(screen.click(&Inventory::new(), Button::Left, false, false), None);
    assert_eq!(screen.held(), None, "the stack was not put back");

    // Empty-handed: out.
    assert_eq!(
        screen.click(&Inventory::new(), Button::Left, false, false),
        Some(Intent::Close),
    );
}


/// **Nothing is drawn outside the panel** -- on either screen this
/// file draws.
///
/// The bug this catches is the one that kept coming back here: a
/// label or a readout placed at a fixed offset from something that
/// later moved, whose text then hangs over the panel's edge. The
/// collisions *inside* the panel (a label written across the row it
/// names) are a different failure and are caught by the eye; this
/// one is caught by arithmetic.
#[test]
fn neither_screen_draws_outside_its_panel() {
    for hearth in [false, true] {
        let mut screen = ChestScreen::new();
        let mut pack = Inventory::new();
        pack.add(primitive_shared::types::BLOCK_COBBLESTONE, 128);
        pack.add(primitive_shared::types::BLOCK_LOG, 9);
        let (kind, fire, block) = if hearth {
            (
                ContainerKind::Hearth(primitive_shared::hearth::Kind::Kiln),
                // Hot, wet and waiting on a hotter fire: every piece of
                // the heat readout drawn at once, so none of it can hang
                // over the panel's edge unnoticed.
                Some(primitive_shared::protocol::HearthState {
                    fuel_left: 60.0,
                    progress: 0.5,
                    degrees: 1580.0,
                    needs: primitive_shared::hearth::COPPER_MELTS_C,
                    wet: true,
                }),
                primitive_shared::types::BLOCK_KILN_LIT,
            )
        } else {
            (ContainerKind::Chest, None, primitive_shared::types::BLOCK_CHEST)
        };
        screen.show((0, 0, 0), pack.clone(), Some(block), kind, fire, None);

        let panel = panel_rect(Layout::of(kind));
        let slack = widgets::SHADOW_OFFSET + 0.001;
        let vertices = screen.build(
            crate::engine::texture::FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &pack,
            crate::ui::lang::Language::English,
        );
        for vertex in vertices.iter().skip(6) {
            let (x, y) = (vertex.position[0], vertex.position[1]);
            assert!(
                x >= panel.x0 - 0.001
                    && x <= panel.x1 + slack
                    && y >= panel.y0 - slack
                    && y <= panel.y1 + 0.001,
                "hearth={hearth}: something is drawn at ({x:.3}, {y:.3}), outside                      the panel ({:.3}..{:.3}, {:.3}..{:.3})",
                panel.x0,
                panel.x1,
                panel.y0,
                panel.y1
            );
        }
    }
}

use super::*;
use primitive_shared::types::{BLOCK_BACKPACK, BLOCK_CHEST, BLOCK_DIRT, BLOCK_STONE};

const AT: (i32, i32, i32) = (4, 30, -7);

fn stocked() -> Inventory {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 12);
    inventory
}

fn opened() -> ChestScreen {
    let mut screen = ChestScreen::new();
    let mut chest = Inventory::new();
    chest.add(BLOCK_DIRT, 30);
    screen.show(AT, chest, Some(BLOCK_CHEST), ContainerKind::Chest, None, None);
    screen
}

fn centre_of(side: Side, slot: usize) -> (f32, f32) {
    let r = slot_rect(side, slot);
    (r.centre_x(), r.centre_y())
}

#[test]
fn a_chest_stack_can_be_carried_to_every_rucksack_square_and_back() {
    use primitive_shared::inventory::BACKPACK_RANGE;
    let mut screen = opened();
    let mut pack = stocked();
    pack.open_backpack();
    screen.set_cursor(Some(centre_of(Side::Chest, 0)));
    screen.click(&pack, Button::Left, false, false);
    let tab = pack_page_rect(true);
    screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
    assert!(screen.click(&pack, Button::Left, false, false).is_none());
    assert_eq!(screen.held(), Some((Side::Chest, 0)));
    for (place, slot) in BACKPACK_RANGE.enumerate() {
        screen.set_cursor(Some(centre_of(Side::Pack, HOTBAR_SLOTS + place)));
        assert_eq!(screen.hovered(), Some((Side::Pack, slot)));
        assert!(screen.square_rect((Side::Pack, slot)).is_some());
    }
    assert!(matches!(screen.click(&pack, Button::Left, false, false),
        Some(Intent::Move { from: (Side::Chest, 0), to: (Side::Pack, slot), half: false }) if slot == BACKPACK_RANGE.end - 1));
    screen.set_cursor(Some(centre_of(Side::Pack, 0)));
    assert_eq!(screen.hovered(), Some((Side::Pack, 0)));
    assert!(pack.close_backpack());
    screen.sync_with(&pack);
    screen.set_cursor(Some(centre_of(Side::Pack, HOTBAR_SLOTS)));
    assert_eq!(screen.hovered(), Some((Side::Pack, HOTBAR_SLOTS)));
}

#[test]
fn a_shut_screen_draws_nothing_and_holds_nothing() {
    let screen = ChestScreen::new();
    assert!(!screen.is_open());
    assert_eq!(screen.at(), None);
    assert!(screen
        .build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &stocked(),
            Language::English,
        )
        .is_empty());
}

#[test]
fn opening_shows_what_the_server_said_is_in_it() {
    let screen = opened();
    assert!(screen.is_open());
    assert_eq!(screen.at(), Some(AT));
    assert!(!screen
        .build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &stocked(),
            Language::English,
        )
        .is_empty());
}

#[test]
fn the_two_grids_never_share_a_cell() {
    // A slot two grids claim is a slot the player cannot aim at:
    // whichever one the hit test happens to find first wins, and it
    // is not the one they clicked.
    for slot in 0..SLOTS {
        for other in 0..SLOTS {
            assert_ne!(
                slot_rect(Side::Chest, slot),
                slot_rect(Side::Pack, other),
                "chest slot {slot} sits on pack slot {other}"
            );
        }
    }
    for a in 0..SLOTS {
        for b in (a + 1)..SLOTS {
            assert_ne!(slot_rect(Side::Chest, a), slot_rect(Side::Chest, b));
        }
    }
}

#[test]
fn the_hit_test_finds_the_slot_that_was_drawn() {
    for side in [Side::Chest, Side::Pack] {
        for slot in 0..SLOTS {
            assert_eq!(
                slot_at(centre_of(side, slot), Layout::Chest),
                Some((side, slot)),
                "{side:?} slot {slot}"
            );
        }
    }
    // ...and nothing at all in the gap between the two grids.
    let between = (0.0, slot_rect(Side::Pack, SLOTS - 1).y1 + grid_split() / 2.0);
    assert_eq!(slot_at(between, Layout::Chest), None);
}

/// **A body is drawn on the pack's leather and a chest on the
/// world's stone** -- the owner's report, "интерфейс трупа имеет не
/// те же текстуры, что инвентарь", turned into the property: the
/// trays and the slab under the belt are the material the pack's own
/// screen is drawn in, and a chest did not move with it.
#[test]
fn a_body_wears_the_packs_material_and_a_chest_keeps_the_stone() {
    // The shipped sheet draws the pack and the world in one material now
    // (`ui::style`, "Three variants"), so the two are told apart under a
    // sheet that still keeps them different: what is being held is that a
    // body *asks for* the pack's surface, whichever material that is.
    let mut sheet = crate::ui::style::Style::parse(crate::ui::style::DEFAULT_SHEET).expect("the sheet");
    sheet.material.bag = crate::ui::style::Material::Paper;
    crate::ui::style::with_style(sheet, a_body_wears_the_packs_material_under_this_sheet);
}

fn a_body_wears_the_packs_material_under_this_sheet() {
    use crate::ui::style::{theme, Surface};
    let tints = |screen: &ChestScreen| -> Vec<[f32; 4]> {
        screen
            .build(FontAtlas::for_test(), &FaceLayers::empty_for_test(), &Inventory::new(), Language::English)
            .iter()
            .map(|v| v.tint)
            .collect()
    };
    let bag = theme(Surface::Bag);
    let stone = theme(Surface::World);
    assert_ne!(bag.tray, stone.tray, "the two materials have one tray, so this proves nothing");

    let body = a_body_with_a_rucksack();
    assert!(body.is_carried());
    let drawn = tints(&body);
    assert!(drawn.contains(&bag.tray), "a body's trays are not the pack's leather");
    assert!(!drawn.contains(&stone.tray), "a body still has a stone tray in it");

    let mut chest = ChestScreen::new();
    chest.show(AT, Inventory::chest(), Some(primitive_shared::types::BLOCK_CHEST), ContainerKind::Chest, None, None);
    assert!(!chest.is_carried());
    let drawn = tints(&chest);
    assert!(drawn.contains(&stone.tray), "a chest lost its stone");
    assert!(!drawn.contains(&bag.tray), "a chest is drawn in leather");
}

/// A body opened with a rucksack's compartment: sixty squares, a
/// stone in the last of them.
fn a_body_with_a_rucksack() -> ChestScreen {
    use primitive_shared::inventory::{Stack, CORPSE_COMPARTMENT};
    use primitive_shared::types::{BLOCK_CORPSE, BLOCK_STONE};
    let mut body = Inventory::body(true);
    body.put_in_slot(CORPSE_COMPARTMENT.end - 1, Stack::new(BLOCK_STONE, 3));
    let mut screen = ChestScreen::new();
    screen.show(AT, body, Some(BLOCK_CORPSE), ContainerKind::Chest, None, None);
    screen
}

/// **A cache's three squares, or six, start at the top of the tray and
/// are clicked where they are drawn**, on the bags' rule -- and no place
/// past them answers, so a finger cannot put a stack into a square the
/// server would refuse (`Roles::Cache`).
#[test]
fn a_bundle_and_a_pot_open_as_their_own_few_squares_clicked_where_they_are_drawn() {
    for (kind, squares) in [(3u8, primitive_shared::cache::BUNDLE_SLOTS), (6u8, primitive_shared::cache::POT_SLOTS)] {
        let layout = Layout::of(ContainerKind::Cache { slots: kind });
        assert_eq!(layout, Layout::Cache(squares));
        let mut reached = Vec::new();
        for place in 0..CHEST_SLOTS {
            let cell = chest_slot_rect(Side::Chest, place);
            let hit = slot_at((cell.centre_x(), cell.centre_y()), layout);
            assert_eq!(hit, chest_square(layout, place).map(|s| (Side::Chest, s)), "place {place}");
            reached.extend(hit.map(|(_, square)| square));
        }
        reached.sort_unstable();
        assert_eq!(reached, (0..squares).collect::<Vec<_>>(), "a cache square has no place, or two");
    }
}

/// **A horse's twelve squares start at the top of the tray and are
/// clicked where they are drawn**: every one of them is under exactly
/// one place, the first is the top-left one, and no place past the
/// twelfth answers at all. See `chest_square` for the orphaned pair.
#[test]
fn saddlebags_read_from_the_top_and_are_clicked_where_they_are_drawn() {
    use primitive_shared::horse::BAGS_SLOTS;
    let mut reached = Vec::new();
    for place in 0..CHEST_SLOTS {
        let cell = chest_slot_rect(Side::Chest, place);
        let hit = slot_at((cell.centre_x(), cell.centre_y()), Layout::Bags);
        assert_eq!(hit, chest_square(Layout::Bags, place).map(|s| (Side::Chest, s)), "place {place}");
        reached.extend(hit.map(|(_, square)| square));
    }
    reached.sort_unstable();
    assert_eq!(reached, (0..BAGS_SLOTS).collect::<Vec<_>>(), "a bag square has no place, or two");
    let first = chest_slot_rect(Side::Chest, (0..CHEST_SLOTS).find(|&p| chest_square(Layout::Bags, p) == Some(0)).unwrap());
    for place in 0..CHEST_SLOTS {
        let other = chest_slot_rect(Side::Chest, place);
        assert!(other.y1 <= first.y1 + 1e-6, "the first bag square is not on the top row");
        assert!(other.y1 < first.y1 - 1e-6 || other.x0 >= first.x0 - 1e-6, "the first bag square is not the leftmost of the top row");
    }
}

/// **The rucksack's compartment is clicked where it is drawn**: every
/// one of its twenty squares is found under the place `build` draws it,
/// the two bare rows under it are nobody's, a tap on a tab turns the
/// page, and a chest -- forty long -- never grows the tabs at all.
#[test]
fn a_bodys_rucksack_compartment_is_clicked_where_it_is_drawn() {
    use primitive_shared::inventory::{BACKPACK_SLOTS, CORPSE_COMPARTMENT};
    let page = Layout::Body { rucksack: true };
    let mut reached = Vec::new();
    for place in 0..CHEST_SLOTS {
        let cell = chest_slot_rect(Side::Chest, place);
        let hit = slot_at((cell.centre_x(), cell.centre_y()), page);
        assert_eq!(hit, chest_square(page, place).map(|s| (Side::Chest, s)), "place {place}");
        reached.extend(hit.map(|(_, square)| square));
    }
    reached.sort_unstable();
    assert_eq!(reached, CORPSE_COMPARTMENT.collect::<Vec<_>>(), "a rucksack square has no place, or two");
    assert_eq!(reached.len(), BACKPACK_SLOTS);
    // The body's own page is a chest's forty, square for place.
    for place in 0..CHEST_SLOTS {
        let cell = chest_slot_rect(Side::Chest, place);
        assert_eq!(
            slot_at((cell.centre_x(), cell.centre_y()), Layout::Body { rucksack: false }),
            Some((Side::Chest, place))
        );
    }

    let mut screen = a_body_with_a_rucksack();
    assert_eq!(screen.layout(), Layout::Body { rucksack: false }, "a body opened on its rucksack");
    let tab = page_tab_rect(true);
    screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
    assert_eq!(screen.click(&Inventory::new(), Button::Left, false, false), None);
    assert_eq!(screen.layout(), Layout::Body { rucksack: true }, "the tab did not turn the page");
    // The stone in the compartment's last square, picked up where it
    // is drawn: the last place of the second row.
    let cell = chest_slot_rect(Side::Chest, HOTBAR_SLOTS + BACKPACK_SLOTS - 1);
    screen.set_cursor(Some((cell.centre_x(), cell.centre_y())));
    let _ = screen.click(&Inventory::new(), Button::Left, false, false);
    assert_eq!(screen.held(), Some((Side::Chest, CORPSE_COMPARTMENT.end - 1)));
    // Turning back keeps it in hand -- that is how it gets to the body.
    let tab = page_tab_rect(false);
    screen.set_cursor(Some((tab.centre_x(), tab.centre_y())));
    let _ = screen.click(&Inventory::new(), Button::Left, false, false);
    assert_eq!(screen.held(), Some((Side::Chest, CORPSE_COMPARTMENT.end - 1)), "the page dropped the stack");

    let mut chest = ChestScreen::new();
    chest.show(AT, Inventory::chest(), Some(primitive_shared::types::BLOCK_CHEST), ContainerKind::Chest, None, None);
    assert_eq!(chest.layout(), Layout::Chest, "a chest grew a rucksack");
}

/// **On a phone the tabs are a finger, inside the panel, clear of the
/// title and of the tray under them** -- and the body's panel still
/// fits a square window.
#[test]
fn a_bodys_tabs_are_a_finger_on_a_phone_and_stay_on_the_panel() {
    for touch in [false, true] {
        let check = || {
            let panel = panel_rect(Layout::Body { rucksack: false });
            assert!(panel.y1 < 1.0 && panel.y0 > -1.0, "the body's panel runs off a square window");
            for rucksack in [false, true] {
                let tab = page_tab_rect(rucksack);
                assert!(tab.x0 >= panel.x0 && tab.x1 <= panel.x1, "a tab left the panel");
                assert!(tab.y1 <= panel.y1 - header_height(), "a tab is under the title");
                assert!(tab.y0 >= chest_tray().y1, "a tab is on the tray");
                if touch {
                    assert!(tab.height() >= widgets::FINGER_SIDE - 1e-4, "a tab under a finger");
                }
            }
            assert!(page_tab_rect(false).x1 < page_tab_rect(true).x0, "the tabs overlap");
        };
        if touch {
            widgets::as_a_phone(check);
        } else {
            check();
        }
    }
}

/// A rack with skins on the frame, at whatever the sky is doing.
fn a_rack(weather: primitive_shared::protocol::RackState) -> ChestScreen {
    use primitive_shared::rack::{HIDE_SLOT, LEATHER_SLOT};
    let mut screen = ChestScreen::new();
    let mut contents = Inventory::new();
    contents.put_in_slot(
        HIDE_SLOT,
        primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_HIDE, 4),
    );
    contents.put_in_slot(
        LEATHER_SLOT,
        primitive_shared::inventory::Stack::new(primitive_shared::types::BLOCK_LEATHER, 2),
    );
    screen.show(
        AT,
        contents,
        Some(primitive_shared::types::BLOCK_DRYING_RACK),
        ContainerKind::Rack,
        None,
        Some(weather),
    );
    screen
}

/// Every state the rack's own line of words can be in.
fn every_sky() -> Vec<primitive_shared::protocol::RackState> {
    use primitive_shared::protocol::RackState;
    vec![
        RackState { progress: 0.0, rate: 1.0, wet: false, near_fire: false },
        RackState { progress: 0.42, rate: 0.6, wet: false, near_fire: false },
        RackState { progress: 0.42, rate: 0.8, wet: false, near_fire: true },
        RackState { progress: 0.42, rate: 0.0, wet: true, near_fire: false },
        RackState { progress: 0.99, rate: 0.0, wet: false, near_fire: false },
    ]
}

#[test]
fn the_rack_screen_stays_inside_its_panel_in_every_language() {
    // **This is the test the rack screen needed most.** Its readout
    // is not a word but a *sentence* -- "rain has stopped it, put it
    // under cover" -- written in four languages, and Polish is a
    // third longer than English in almost every string this game
    // has. A line that overruns the panel is drawn across the world
    // beside it, which reads as a bug rather than as a layout
    // choice.
    let panel = panel_rect(Layout::Rack);
    let slack = 0.02;
    for language in Language::ALL.iter().copied() {
        for weather in every_sky() {
            let screen = a_rack(weather);
            let vertices = screen.build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &stocked(),
                language,
            );
            for v in &vertices {
                let [x, y] = v.position;
                if x.abs() > 4.0 {
                    continue; // the scrim
                }
                assert!(
                    x >= panel.x0 - slack && x <= panel.x1 + slack,
                    "{language:?} draws at x={x}, outside a panel of {}..{}",
                    panel.x0,
                    panel.x1
                );
                assert!(
                    y >= panel.y0 - slack && y <= panel.y1 + slack,
                    "{language:?} draws at y={y}, outside a panel of {}..{}",
                    panel.y0,
                    panel.y1
                );
            }
        }
    }
}

#[test]
fn every_rack_slot_finds_itself_and_the_pack_below_it() {
    // The hit test is told which screen is up; told the wrong one it
    // hands a click on the frame to whatever a chest has in that
    // corner, which is a stack of something going somewhere the
    // player did not ask for.
    for slot in 0..primitive_shared::rack::USED_SLOTS {
        let rect = rack_slot_rect(slot).expect("a rack slot");
        assert_eq!(
            slot_at((rect.centre_x(), rect.centre_y()), Layout::Rack),
            Some((Side::Chest, slot)),
            "rack slot {slot} misses itself"
        );
    }
    for slot in 0..SLOTS {
        let centre = centre_of(Side::Pack, slot);
        assert_eq!(slot_at(centre, Layout::Rack), Some((Side::Pack, slot)));
    }
    // ...and the rack's own slots are clear of the pack's grid, or
    // one of them would be unreachable.
    for slot in 0..primitive_shared::rack::USED_SLOTS {
        let rect = rack_slot_rect(slot).expect("a rack slot");
        assert!(
            rect.y0 > slot_rect(Side::Pack, SLOTS - 1).y1,
            "the rack's slot {slot} overlaps the pack"
        );
    }
}

#[test]
fn a_rack_reports_what_the_weather_is_doing_to_it() {
    // The fingerprint the frame loop rebuilds on. Without the sky in
    // it, the bar is a photograph: a rack's contents do not change
    // for twelve minutes, so a key made of the slots alone says
    // nothing has happened for the whole of the wait.
    use primitive_shared::protocol::RackState;
    let still = a_rack(RackState { progress: 0.10, rate: 1.0, wet: false, near_fire: false });
    let later = a_rack(RackState { progress: 0.20, rate: 1.0, wet: false, near_fire: false });
    assert_ne!(still.ui_key(), later.ui_key(), "the drying bar never redraws");
}

#[test]
fn nothing_the_screen_draws_escapes_its_panel() {
    // The panel is exactly as wide as ten slots, so it is the text
    // that overruns it -- a readout or a line of hints one word too
    // long ends up lying on the world beside the screen, which is
    // the one mistake here that looks like a bug rather than a
    // layout choice.
    let screen = opened();
    let mut pack = stocked();
    pack.add(BLOCK_DIRT, 128);
    let vertices = screen.build(
        FontAtlas::for_test(),
        &FaceLayers::empty_for_test(),
        &pack,
        Language::English,
    );
    let panel = panel_rect(Layout::Chest);
    // Borders are drawn outside what they frame, and the panel's
    // shadow is further out still; neither is content.
    let slack = 0.02;
    for v in &vertices {
        let [x, y] = v.position;
        if x.abs() > 4.0 {
            continue; // the scrim, which covers the whole screen
        }
        assert!(
            x >= panel.x0 - slack && x <= panel.x1 + slack,
            "something is drawn at x={x}, outside a panel of {}..{}",
            panel.x0,
            panel.x1
        );
        assert!(
            y >= panel.y0 - slack && y <= panel.y1 + slack,
            "something is drawn at y={y}, outside a panel of {}..{}",
            panel.y0,
            panel.y1
        );
    }
}

#[test]
fn the_whole_screen_fits_a_square_window() {
    // Authored as if the window were square, and the shader divides
    // x by the aspect -- so a square window is the worst case.
    let panel = panel_rect(Layout::Chest);
    assert!(panel.x0 > -1.0 && panel.x1 < 1.0, "runs off the sides");
    assert!(panel.y0 > -1.0 && panel.y1 < 1.0, "runs off the top or bottom");
    for side in [Side::Chest, Side::Pack] {
        for slot in 0..SLOTS {
            let cell = slot_rect(side, slot);
            assert!(cell.x0 >= panel.x0 && cell.x1 <= panel.x1, "a slot left the panel");
            assert!(cell.y0 >= panel.y0 && cell.y1 <= panel.y1, "a slot left the panel");
        }
    }
}

#[test]
fn a_click_picks_up_and_a_second_one_moves_it() {
    let mut screen = opened();
    let pack = stocked();
    screen.set_cursor(Some(centre_of(Side::Chest, 0)));
    assert_eq!(screen.click(&pack, Button::Left, false, false), None, "the pick-up moved something");
    assert_eq!(screen.held(), Some((Side::Chest, 0)));

    screen.set_cursor(Some(centre_of(Side::Pack, 3)));
    assert_eq!(
        screen.click(&pack, Button::Left, false, false),
        Some(Intent::Move {
            from: (Side::Chest, 0),
            to: (Side::Pack, 3),
            half: false,
        })
    );
    assert_eq!(screen.held(), None, "the stack stayed in hand");
}

#[test]
fn a_right_click_places_half_and_keeps_the_rest() {
    let mut screen = opened();
    let pack = stocked();
    screen.set_cursor(Some(centre_of(Side::Chest, 0)));
    screen.click(&pack, Button::Left, false, false);
    screen.set_cursor(Some(centre_of(Side::Chest, 5)));
    assert_eq!(
        screen.click(&pack, Button::Right, false, false),
        Some(Intent::Move {
            from: (Side::Chest, 0),
            to: (Side::Chest, 5),
            half: true,
        })
    );
    assert_eq!(screen.held(), Some((Side::Chest, 0)), "the rest was dropped");
}

#[test]
fn shift_click_sends_a_stack_straight_across() {
    let mut screen = opened();
    let pack = stocked();
    screen.set_cursor(Some(centre_of(Side::Pack, 0)));
    assert_eq!(
        screen.click(&pack, Button::Left, true, false),
        Some(Intent::QuickMove(Side::Pack, 0))
    );
    assert_eq!(screen.held(), None, "a quick move picked something up as well");
}

#[test]
fn picking_up_an_empty_slot_is_not_a_gesture() {
    let mut screen = opened();
    let pack = stocked();
    screen.set_cursor(Some(centre_of(Side::Chest, 30)));
    assert_eq!(screen.click(&pack, Button::Left, false, false), None);
    assert_eq!(screen.held(), None);
}

#[test]
fn clicking_outside_the_grids_cancels_rather_than_losing_it() {
    let mut screen = opened();
    let pack = stocked();
    screen.set_cursor(Some(centre_of(Side::Chest, 0)));
    screen.click(&pack, Button::Left, false, false);
    assert!(screen.held().is_some());
    screen.set_cursor(Some((0.0, 0.95)));
    assert_eq!(screen.click(&pack, Button::Left, false, false), None);
    assert_eq!(screen.held(), None, "the pick-up survived a click on nothing");
}

#[test]
fn a_pick_up_is_dropped_when_the_slot_changes_underneath_it() {
    // The chest is the one place another player can change a slot
    // between the two halves of a gesture. Completing it then sends
    // whatever happens to be there now, which is how someone throws
    // away something they never touched.
    let mut screen = opened();
    let pack = stocked();
    screen.set_cursor(Some(centre_of(Side::Chest, 0)));
    screen.click(&pack, Button::Left, false, false);
    assert!(screen.held().is_some());

    let mut emptied = Inventory::new();
    emptied.add(BLOCK_STONE, 1);
    screen.show(AT, emptied, None, ContainerKind::Chest, None, None);
    assert_eq!(screen.held(), None, "the gesture survived the chest changing");
}

#[test]
fn opening_a_different_chest_starts_over() {
    let mut screen = opened();
    let pack = stocked();
    screen.set_cursor(Some(centre_of(Side::Chest, 0)));
    screen.click(&pack, Button::Left, false, false);
    screen.show((99, 40, 99), Inventory::new(), Some(BLOCK_CHEST), ContainerKind::Chest, None, None);
    assert_eq!(screen.at(), Some((99, 40, 99)));
    assert_eq!(screen.held(), None);
}

#[test]
fn closing_forgets_the_chest_and_what_was_in_it() {
    let mut screen = opened();
    screen.close();
    assert!(!screen.is_open());
    assert_eq!(screen.at(), None);
    assert!(screen
        .build(
            FontAtlas::for_test(),
            &FaceLayers::empty_for_test(),
            &stocked(),
            Language::English,
        )
        .is_empty());
}

#[test]
fn an_update_already_on_its_way_does_not_reopen_a_container_the_player_shut() {
    // The hearth's next tick was in the socket when Escape was
    // pressed, and it opened the screen again under the player's hand.
    let mut screen = opened();
    screen.close_by_player();
    assert!(!screen.is_open());
    assert!(
        !screen.wants_state_for(AT),
        "an update sent before the server heard the close would open it again"
    );
    assert!(
        screen.wants_state_for((99, 40, 99)),
        "shutting one container refused every other"
    );
    // Asking again is a new question, and its answer is wanted.
    screen.asked_to_open();
    assert!(screen.wants_state_for(AT), "the player asked and was refused");
}

#[test]
fn a_container_the_server_shut_is_not_held_against_the_next_answer() {
    // A death or a broken chest is the server letting go, not the
    // player turning something down.
    let mut screen = opened();
    screen.close();
    assert!(screen.wants_state_for(AT));
}

/// Draws the screen into a PNG, for looking at.
///
/// Layout is the one thing here no assertion settles: labels that
/// collide, a readout that runs into the grid beside it and a panel
/// with a hole in the middle of it all pass every test in this file
/// and are obvious in a picture.
///
/// ```text
/// cargo test -p primitive_client --bins -- --ignored --nocapture dump_the_chest
/// ```
#[test]
#[ignore = "diagnostic: writes a picture of the screen"]
fn dump_the_chest_to_a_png() {
    use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_LOG, BLOCK_SAND};

    let mut chest = Inventory::new();
    chest.add(BLOCK_COBBLESTONE, 200);
    chest.add(BLOCK_LOG, 12);
    chest.add(BLOCK_SAND, 64);
    let mut screen = ChestScreen::new();
    screen.show(AT, chest, Some(BLOCK_CHEST), ContainerKind::Chest, None, None);

    let mut pack = stocked();
    pack.add(BLOCK_DIRT, 30);
    screen.set_cursor(Some(centre_of(Side::Chest, 1)));

    let vertices = screen.build(
        FontAtlas::for_test(),
        &FaceLayers::empty_for_test(),
        &pack,
        Language::English,
    );
    let path = std::env::var("PRIMITIVE_UI_DUMP")
        .unwrap_or_else(|_| "target/chest_screen.png".to_string());
    widgets::dump_to_png(&vertices, 1600, 900, &path);
    println!("wrote {path}");
}

#[test]
fn a_dead_players_pack_is_not_called_a_chest() {
    // The two blocks share every gesture and every pixel of layout,
    // so the heading is the only thing that tells a player whether
    // they are looking at somewhere they put things or somewhere
    // they lost them.
    let mut screen = ChestScreen::new();
    screen.show(AT, Inventory::new(), Some(BLOCK_BACKPACK), ContainerKind::Chest, None, None);
    assert_eq!(screen.heading(), Msg::Backpack);

    // An update with no block -- the chunk has not arrived, or this
    // is the answer to a gesture rather than to an open -- must not
    // quietly rename it.
    screen.show(AT, Inventory::new(), None, ContainerKind::Chest, None, None);
    assert_eq!(screen.heading(), Msg::Backpack, "an update renamed the screen");

    // ...and moving to a real chest goes back to the other word.
    screen.show((1, 2, 3), Inventory::new(), Some(BLOCK_CHEST), ContainerKind::Chest, None, None);
    assert_eq!(screen.heading(), Msg::Chest);
    screen.close();
    assert_eq!(screen.heading(), Msg::Chest, "a shut screen kept the last word");
}

#[test]
fn every_heading_fits_the_panel_in_every_language() {
    // The heading is drawn left-aligned into a band exactly as wide
    // as the panel, and the panel is exactly ten slots wide. A word
    // one letter too long in one language runs off the side of the
    // screen, and only that language ever sees it.
    for block in [BLOCK_CHEST, BLOCK_BACKPACK] {
        for &language in Language::ALL {
            let mut screen = ChestScreen::new();
            screen.show(AT, Inventory::new(), Some(block), ContainerKind::Chest, None, None);
            let vertices = screen.build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &stocked(),
                language,
            );
            let panel = panel_rect(Layout::Chest);
            for v in &vertices {
                let x = v.position[0];
                if x.abs() > 4.0 {
                    continue; // the scrim
                }
                assert!(
                    x <= panel.x1 + 0.02,
                    "{language:?} draws at x={x}, past a panel edge of {}",
                    panel.x1
                );
            }
        }
    }
}

#[test]
fn a_click_before_the_mouse_has_moved_does_nothing() {
    // The cursor is only known once it has moved over the window.
    let mut screen = ChestScreen::new();
    screen.show(AT, Inventory::new(), Some(BLOCK_CHEST), ContainerKind::Chest, None, None);
    screen.set_cursor(None);
    assert_eq!(screen.click(&stocked(), Button::Left, false, false), None);
}
