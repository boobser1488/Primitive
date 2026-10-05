use super::*;
use primitive_shared::protocol::ContainerKind;
use primitive_shared::stall::{STOCK, TAKINGS};
use primitive_shared::types::{BLOCK_FLINT, BLOCK_HIDE, BLOCK_STALL};

const AT: (i32, i32, i32) = (4, 20, 4);
const FLINT_FOR_HIDE: Offer = Offer { give: BLOCK_FLINT, give_count: 4, take: BLOCK_HIDE, take_count: 1 };
/// As long as a name may be (`MAX_USERNAME_LEN`), in the widest letters.
const LONG_NAME: &str = "WWWWWWWWWWWWWWWWWWWWWWWW";

fn a_stall(yours: bool, owner: &str) -> ChestScreen {
    let mut screen = ChestScreen::new();
    screen.show_stall(StallView { at: AT, owner: owner.to_string(), yours, offers: vec![Some(FLINT_FOR_HIDE), None, None] });
    let mut store = Inventory::chest();
    store.add_within(STOCK, BLOCK_FLINT, 12);
    store.add_within(TAKINGS, BLOCK_HIDE, 2);
    screen.show(AT, store, Some(BLOCK_STALL), ContainerKind::Stall, None, None);
    screen
}

fn centre(rect: Rect) -> (f32, f32) {
    (rect.centre_x(), rect.centre_y())
}

#[test]
fn a_stall_opens_as_a_stall_and_knows_whose_it_is() {
    let screen = a_stall(false, "ada");
    assert_eq!(screen.layout(), Layout::Stall);
    assert_eq!(screen.heading(), Msg::Stall);
    assert_eq!(screen.stall().map(|v| v.owner.as_str()), Some("ada"));
}

#[test]
fn every_stall_control_and_square_is_clicked_where_it_is_drawn() {
    for yours in [true, false] {
        for control in stall_controls(yours) {
            let at = centre(stall_control_rect(control));
            assert_eq!(stall_control_at(at, yours), Some(control), "{control:?} is not clicked where it is drawn");
            assert_eq!(slot_at(at, Layout::Stall), None, "{control:?} is drawn over a square");
        }
        for slot in STOCK.chain(TAKINGS) {
            let at = centre(stall_slot_rect(slot).expect("a stall square"));
            assert_eq!(slot_at(at, Layout::Stall), Some((Side::Chest, slot)), "square {slot} is not clicked where it is drawn");
            assert_eq!(stall_control_at(at, yours), None, "a price control is drawn over square {slot}");
        }
    }
    // ...and the pack under it is still the pack.
    for slot in 0..SLOTS {
        let at = centre(slot_rect(Side::Pack, slot));
        assert_eq!(slot_at(at, Layout::Stall), Some((Side::Pack, slot)));
    }
}

#[test]
fn a_buyers_row_has_no_price_controls_where_the_owners_has_them() {
    let step = StallControl::Step { row: 0, take: false, up: true };
    assert_eq!(stall_control_at(centre(stall_control_rect(step)), false), None, "a buyer can press the owner's +");
}

#[test]
fn every_stall_control_is_no_smaller_than_the_squares_beside_it() {
    // See the note in `stall_control_rect` for why a square and not a
    // finger: seven controls a row, ten columns.
    const SLACK: f32 = 1e-4;
    for control in stall_controls(true) {
        let rect = stall_control_rect(control);
        assert!(rect.width() >= CELL - SLACK && rect.height() >= CELL - SLACK, "{control:?} is smaller than a square");
    }
}

#[test]
fn the_stall_stands_in_its_own_tray_clear_of_the_pack() {
    let tray = work_tray(Layout::Stall).expect("a stall has a tray");
    let lowest = stall_slot_rect(TAKINGS.start).unwrap();
    assert!(lowest.y0 > tray.y0, "the till hangs out of the bottom of its tray");
    assert!(tray.y0 > pack_tray().y1, "the stall's tray runs into the pack's");
    let highest = stall_control_rect(StallControl::Action(0));
    assert!(highest.y1 < panel_rect(Layout::Stall).y1 - header_height(), "the first price row is under the heading");
}

#[test]
fn nothing_on_a_stall_runs_off_its_panel_in_any_language() {
    let panel = panel_rect(Layout::Stall);
    let slack = 0.02;
    for &language in Language::ALL {
        for yours in [true, false] {
            let mut screen = a_stall(yours, LONG_NAME);
            screen.set_cursor(Some(centre(stall_control_rect(StallControl::Action(0)))));
            let mut pack = Inventory::new();
            pack.add(BLOCK_HIDE, 3);
            for v in screen.build(FontAtlas::for_test(), &FaceLayers::empty_for_test(), &pack, language) {
                let [x, y] = v.position;
                if x.abs() > 4.0 {
                    continue; // the scrim
                }
                assert!(
                    x >= panel.x0 - slack && x <= panel.x1 + slack && y >= panel.y0 - slack && y <= panel.y1 + slack,
                    "{language:?}, owner {yours}: something is drawn at ({x}, {y}), off a panel of {panel:?}"
                );
            }
        }
    }
}

#[test]
fn an_owner_names_a_price_by_holding_things_up_to_its_squares() {
    let mut screen = a_stall(true, "ada");
    let mut pack = Inventory::new();
    pack.add(BLOCK_HIDE, 1);
    let click = |screen: &mut ChestScreen, pack: &Inventory, at: (f32, f32)| {
        screen.set_cursor(Some(at));
        screen.click(pack, Button::Left, false, false)
    };
    // A flint lifted off the counter and held to row 1's goods square:
    // half a price, kept on the screen.
    assert_eq!(click(&mut screen, &pack, centre(stall_slot_rect(STOCK.start).unwrap())), None);
    assert_eq!(click(&mut screen, &pack, centre(stall_control_rect(StallControl::Give(1)))), None);
    assert_eq!(screen.held(), None, "the sample stayed in hand after naming the goods");
    for _ in 0..2 {
        let more = StallControl::Step { row: 1, take: false, up: true };
        assert_eq!(click(&mut screen, &pack, centre(stall_control_rect(more))), None, "half a price was sent");
    }
    // ...and a hide out of the pack held to its price square finishes it.
    let hide = (0..SLOTS).find(|&s| pack.block_in(s) == Some(BLOCK_HIDE)).unwrap();
    assert_eq!(click(&mut screen, &pack, centre(slot_rect(Side::Pack, hide))), None);
    let asked = click(&mut screen, &pack, centre(stall_control_rect(StallControl::Take(1))));
    assert_eq!(
        asked,
        Some(Intent::SetOffer { row: 1, offer: Some(Offer { give: BLOCK_FLINT, give_count: 3, take: BLOCK_HIDE, take_count: 1 }) })
    );
    // REMOVE on a row with a price takes it down.
    let removed = click(&mut screen, &pack, centre(stall_control_rect(StallControl::Action(0))));
    assert_eq!(removed, Some(Intent::SetOffer { row: 0, offer: None }));
}

#[test]
fn a_buyer_asks_for_the_price_it_was_shown_and_cannot_lift_the_counter() {
    let mut screen = a_stall(false, "ada");
    let pack = Inventory::new();
    screen.set_cursor(Some(centre(stall_slot_rect(STOCK.start).unwrap())));
    assert_eq!(screen.click(&pack, Button::Left, false, false), None);
    assert_eq!(screen.held(), None, "a buyer picked something up off somebody else's counter");
    screen.set_cursor(Some(centre(stall_control_rect(StallControl::Action(0)))));
    assert_eq!(screen.click(&pack, Button::Left, false, false), Some(Intent::Buy { row: 0, offer: FLINT_FOR_HIDE }));
    // A row with no price asks nothing.
    screen.set_cursor(Some(centre(stall_control_rect(StallControl::Action(2)))));
    assert_eq!(screen.click(&pack, Button::Left, false, false), None);
}

#[test]
fn a_price_changed_by_the_owner_redraws_the_buyers_screen() {
    let mut screen = a_stall(false, "ada");
    let before = screen.ui_key();
    screen.show_stall(StallView { at: AT, owner: "ada".into(), yours: false, offers: vec![Some(Offer { take_count: 2, ..FLINT_FOR_HIDE }), None, None] });
    assert_ne!(screen.ui_key(), before, "a new price would not be drawn until something else changed");
}
