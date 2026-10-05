use super::*;
use crate::ui::split_bar::Choice;
use primitive_shared::protocol::ContainerKind;
use primitive_shared::types::{BLOCK_CHEST, BLOCK_DIRT, BLOCK_STONE};

const AT: (i32, i32, i32) = (2, 30, 2);

fn on_glass(kind: ContainerKind) -> ChestScreen {
    let mut screen = ChestScreen::new();
    let mut chest = Inventory::new();
    chest.add(BLOCK_DIRT, 30);
    screen.show(AT, chest, Some(BLOCK_CHEST), kind, None, None);
    screen.set_touch(true);
    screen
}

fn tap(screen: &mut ChestScreen, pack: &Inventory, at: Rect) -> Option<Intent> {
    screen.set_cursor(Some((at.centre_x(), at.centre_y())));
    screen.click(pack, Button::Left, false, false)
}

fn press(screen: &mut ChestScreen, pack: &Inventory, choice: Choice) -> Option<Intent> {
    let bar = screen.split_bar(pack).expect("a finger's stack came with no bar");
    let at = bar.buttons.iter().find(|(c, _)| *c == choice).expect("no such button").1;
    tap(screen, pack, at)
}

/// **A finger puts part of a stack in a chest, and sends a whole one
/// across, with taps** -- the right button and the shift-click, which
/// it has neither of.
#[test]
fn a_finger_splits_into_a_chest_and_sends_a_stack_across_with_taps() {
    widgets::with_touch(true, || {
        let mut pack = Inventory::new();
        pack.add(BLOCK_STONE, 12);
        let mut screen = on_glass(ContainerKind::Chest);
        tap(&mut screen, &pack, slot_rect(Side::Pack, 0));
        assert_eq!(screen.held(), Some((Side::Pack, 0)));
        press(&mut screen, &pack, Choice::Half);
        press(&mut screen, &pack, Choice::Less);
        assert_eq!(
            tap(&mut screen, &pack, slot_rect(Side::Chest, 12)),
            Some(Intent::MoveSome { from: (Side::Pack, 0), to: (Side::Chest, 12), count: 5 }),
        );
        assert_eq!(screen.held(), Some((Side::Pack, 0)), "the rest did not stay in hand");
        assert_eq!(press(&mut screen, &pack, Choice::Across { up: true }), Some(Intent::QuickMove(Side::Pack, 0)));
        assert_eq!(screen.held(), None);
        // ...and out of the chest the arrow points down.
        tap(&mut screen, &pack, slot_rect(Side::Chest, 0));
        assert_eq!(press(&mut screen, &pack, Choice::Across { up: false }), Some(Intent::QuickMove(Side::Chest, 0)));
    });
}

#[test]
fn a_mouse_at_a_chest_never_sees_a_fingers_bar() {
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 12);
    let mut screen = on_glass(ContainerKind::Chest);
    screen.set_touch(false);
    tap(&mut screen, &pack, slot_rect(Side::Pack, 0));
    assert!(screen.split_bar(&pack).is_none());
    assert_eq!(
        tap(&mut screen, &pack, slot_rect(Side::Chest, 12)),
        Some(Intent::Move { from: (Side::Pack, 0), to: (Side::Chest, 12), half: false }),
    );
}

/// **From every square of every container, the bar stays inside the
/// panel, off the square it is about, a finger per button, and answers
/// where it is drawn** -- a chest, a hearth, a rack, a jug, a stall and
/// saddlebags, from both sides.
#[test]
fn a_fingers_bar_stays_in_the_panel_and_off_its_square_in_every_container() {
    widgets::with_touch(true, || {
        for kind in [
            ContainerKind::Chest,
            ContainerKind::Hearth(primitive_shared::hearth::Kind::Kiln),
            ContainerKind::Rack,
            ContainerKind::Vessel,
            ContainerKind::Stall,
            ContainerKind::Saddlebags,
        ] {
            let mut screen = on_glass(kind);
            // Twelve of something in every square of the pack, so the
            // bar is the full one from every pack square.
            let mut stones = Inventory::new();
            for slot in 0..side_slots(Side::Pack) {
                stones.put_in_slot(slot, primitive_shared::inventory::Stack::new(BLOCK_STONE, 12));
            }
            let panel = panel_rect(screen.layout());
            let inside = Rect::new(
                panel.x0 + widgets::PANEL_BORDER,
                panel.y0 + widgets::PANEL_BORDER,
                panel.x1 - widgets::PANEL_BORDER,
                panel.y1 - widgets::PANEL_BORDER,
            );
            let squares: Vec<(Side, usize)> = (0..side_slots(Side::Pack))
                .map(|slot| (Side::Pack, slot))
                .chain((0..side_slots(Side::Chest)).map(|slot| (Side::Chest, slot)))
                .filter(|&held| screen.square_rect(held).is_some())
                .collect();
            assert!(squares.len() > 40, "{kind:?}: hardly any squares were found");
            for held in squares {
                screen.held = Some(held);
                let square = screen.square_rect(held).expect("drawn");
                let bar = screen.split_bar(&stones).expect("no bar");
                assert!(widgets::holds(inside, bar.plate, 1e-4), "{kind:?}: the bar from {held:?} leaves the panel");
                assert!(
                    !widgets::crossing(bar.plate, square, 0.0),
                    "{kind:?}: the bar covers {held:?}, the square it is about",
                );
                for (choice, rect) in &bar.buttons {
                    assert!(rect.width() >= widgets::FINGER_SIDE - 1e-5 && rect.height() >= widgets::FINGER_SIDE - 1e-5);
                    assert_eq!(bar.at((rect.centre_x(), rect.centre_y())), Some(*choice));
                }
                // The rectangle a square is drawn in is the one it is
                // clicked in: `square_rect` is `slot_at` backwards.
                assert_eq!(slot_at((square.centre_x(), square.centre_y()), screen.layout()), Some(held));
            }
        }
    });
}
