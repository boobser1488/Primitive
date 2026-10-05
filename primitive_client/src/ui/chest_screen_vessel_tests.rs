use super::*;
use primitive_shared::inventory::{filled_jug, Stack, JUG_UNITS, VESSEL_SLOT};
use primitive_shared::protocol::{ClientMessage, ContainerKind};
use primitive_shared::types::{jug_of, BLOCK_GRAIN, BLOCK_JUG, BLOCK_STONE};

/// Where the jug sits in the pack in every test here: not slot zero,
/// so a mapping that confused "the jug's slot" with "the jug's one
/// slot" would show.
const JUG: usize = 2;

fn a_pack_with_grain_in_the_jug(grain: u32) -> Inventory {
    let mut pack = Inventory::new();
    pack.put_in_slot(JUG, filled_jug(BLOCK_GRAIN, grain));
    pack.put_in_slot(4, Stack::new(BLOCK_GRAIN, 30));
    pack
}

#[test]
fn every_vessel_slot_is_clicked_where_it_is_drawn() {
    let rect = vessel_slot_rect(VESSEL_SLOT).expect("a jug has its slot");
    assert_eq!(
        slot_at((rect.centre_x(), rect.centre_y()), Layout::Vessel),
        Some((Side::Chest, VESSEL_SLOT)),
        "the jug's slot misses itself"
    );
    assert_eq!(vessel_slot_rect(VESSEL_SLOT + 1), None, "a jug grew a second slot");
    for slot in 0..SLOTS {
        let cell = slot_rect(Side::Pack, slot);
        assert_eq!(
            slot_at((cell.centre_x(), cell.centre_y()), Layout::Vessel),
            Some((Side::Pack, slot)),
            "pack slot {slot} under a jug"
        );
    }
    assert!(
        rect.y0 > slot_rect(Side::Pack, SLOTS - 1).y1,
        "the jug's slot overlaps the pack"
    );
    let panel = panel_rect(Layout::Vessel);
    assert!(rect.x0 >= panel.x0 && rect.x1 <= panel.x1 && rect.y1 <= panel.y1);
}

#[test]
fn the_jug_screen_stays_inside_its_panel_in_every_language() {
    // Both lines under the slot are sentences, and the empty one names
    // four goods -- the longest words this screen has, in whichever
    // language makes them longest.
    let panel = panel_rect(Layout::Vessel);
    let slack = 0.02;
    for language in Language::ALL.iter().copied() {
        for grain in [0, 7, JUG_UNITS] {
            let pack = a_pack_with_grain_in_the_jug(grain);
            let mut screen = ChestScreen::new();
            screen.show_held_vessel(JUG, &pack);
            let vertices = screen.build(
                FontAtlas::for_test(),
                &FaceLayers::empty_for_test(),
                &pack,
                language,
            );
            assert!(!vertices.is_empty(), "an open jug drew nothing");
            for v in &vertices {
                let [x, y] = v.position;
                if x.abs() > 4.0 {
                    continue; // the scrim
                }
                assert!(
                    x >= panel.x0 - slack && x <= panel.x1 + slack,
                    "{language:?}, {grain} grain: drawn at x={x}, outside {}..{}",
                    panel.x0,
                    panel.x1
                );
                assert!(
                    y >= panel.y0 - slack && y <= panel.y1 + slack,
                    "{language:?}, {grain} grain: drawn at y={y}, outside {}..{}",
                    panel.y0,
                    panel.y1
                );
            }
        }
    }
}

#[test]
fn the_jug_screens_words_never_cover_its_slot_or_the_pack() {
    use crate::ui::widgets::cell_height;
    let slot = vessel_slot_rect(VESSEL_SLOT).expect("a jug has its slot");
    let pack_top = slot_rect(Side::Pack, HOTBAR_SLOTS).y1;
    assert!(vessel_reading_y() <= slot.y0, "the reading is written across the slot");
    let status_bottom = vessel_status_y() - cell_height(0.68);
    assert!(
        vessel_status_y() <= vessel_reading_y() - cell_height(0.72),
        "the status line is written across the reading"
    );
    assert!(status_bottom > pack_top, "the status line is written across the pack");
}

#[test]
fn the_jug_in_the_hand_cannot_be_poured_into_itself() {
    let into_the_jug = |from| Intent::Move {
        from: (Side::Pack, from),
        to: (Side::Chest, VESSEL_SLOT),
        half: false,
    };
    assert!(held_vessel_message(into_the_jug(JUG), JUG).is_none(), "the jug was poured into itself");
    assert!(held_vessel_message(Intent::QuickMove(Side::Pack, JUG), JUG).is_none());
    // ...nor dragged away from under the screen looking into it.
    for (from, to) in [(JUG, 5), (5, JUG)] {
        let intent = Intent::Move { from: (Side::Pack, from), to: (Side::Pack, to), half: false };
        assert!(held_vessel_message(intent, JUG).is_none(), "the open jug moved {from} -> {to}");
    }
    let taken_into_it = Intent::Move {
        from: (Side::Chest, VESSEL_SLOT),
        to: (Side::Pack, JUG),
        half: true,
    };
    assert!(held_vessel_message(taken_into_it, JUG).is_none());

    // Every other square is an ordinary pour, take or move.
    assert!(matches!(
        held_vessel_message(into_the_jug(4), JUG),
        Some(ClientMessage::PourIntoJug { from: 4, jug: 2 })
    ));
    assert!(matches!(
        held_vessel_message(
            Intent::Move { from: (Side::Chest, VESSEL_SLOT), to: (Side::Pack, 7), half: true },
            JUG
        ),
        Some(ClientMessage::TakeFromJug { jug: 2, to: 7, half: true })
    ));
    assert!(matches!(
        held_vessel_message(Intent::QuickMove(Side::Chest, VESSEL_SLOT), JUG),
        Some(ClientMessage::EmptyJug { slot: 2 })
    ));
    assert!(matches!(
        held_vessel_message(
            Intent::Move { from: (Side::Pack, 4), to: (Side::Pack, 8), half: true },
            JUG
        ),
        Some(ClientMessage::SplitSlot { from: 4, to: 8 })
    ));
    assert!(held_vessel_message(Intent::BulkMove { to_chest: true }, JUG).is_none());
}

#[test]
fn a_jug_open_in_the_hand_shows_what_is_in_it_and_shuts_when_it_leaves() {
    let pack = a_pack_with_grain_in_the_jug(7);
    let mut screen = ChestScreen::new();
    screen.show_held_vessel(JUG, &pack);
    assert!(screen.is_open());
    assert_eq!(screen.held_vessel(), Some(JUG));
    assert_eq!(screen.layout(), Layout::Vessel);
    assert_eq!(screen.heading(), Msg::Jug);
    assert_eq!(screen.contents.count_in(VESSEL_SLOT), 7);

    // A pour lands: the next pack snapshot is the next picture of it.
    let poured = a_pack_with_grain_in_the_jug(12);
    screen.sync_with(&poured);
    assert_eq!(screen.contents.count_in(VESSEL_SLOT), 12, "the screen kept an old jug");

    // The jug is thrown out: the screen shuts rather than guessing.
    let mut gone = poured.clone();
    gone.take_slot(JUG);
    screen.sync_with(&gone);
    assert!(!screen.is_open(), "a screen stayed open on a jug that is not there");
}

#[test]
fn only_a_jug_that_can_hold_goods_opens_in_the_hand() {
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_STONE, 3));
    pack.put_in_slot(1, Stack::new(jug_of(primitive_shared::body::Water::Fresh), 1));
    pack.put_in_slot(2, Stack::new(BLOCK_JUG, 1));
    for slot in [0, 1, 5] {
        let mut screen = ChestScreen::new();
        screen.show_held_vessel(slot, &pack);
        assert!(!screen.is_open(), "slot {slot} opened as a jug");
    }
    let mut screen = ChestScreen::new();
    screen.show_held_vessel(2, &pack);
    assert!(screen.is_open(), "an empty jug would not open");
}

#[test]
fn a_jug_on_a_table_is_the_same_screen_and_can_be_tapped_shut() {
    let mut contents = Inventory::new();
    contents.put_in_slot(VESSEL_SLOT, Stack::new(BLOCK_GRAIN, 3));
    let mut screen = ChestScreen::new();
    screen.show((1, 2, 3), contents, Some(BLOCK_JUG), ContainerKind::Vessel, None, None);
    assert_eq!(screen.layout(), Layout::Vessel);
    assert_eq!(screen.heading(), Msg::Jug);
    assert_eq!(screen.held_vessel(), None, "a jug on a table was taken for the jug in hand");

    let panel = panel_rect(Layout::Vessel);
    screen.set_cursor(Some((panel.x0 - 0.02, panel.centre_y())));
    assert_eq!(screen.click(&Inventory::new(), Button::Left, false, false), Some(Intent::Close));
}
