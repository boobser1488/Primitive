use super::*;
use crate::types::{BLOCK_PEBBLE, BLOCK_STONE};

fn with_map() -> Inventory {
    let mut pack = Inventory::new();
    pack.add(BLOCK_MAP, 1);
    pack
}

fn without() -> Inventory {
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 4);
    pack
}

#[test]
fn a_walk_with_no_map_in_the_pack_is_not_written_down() {
    let mut trail = Trail::default();
    assert!(trail.walk(0, 0, &without()).is_empty());
    assert!(trail.is_empty(), "the land filled in for a player carrying nothing");
    assert!(!trail.knows(0, 0));
    trail.walk(0, 0, &with_map());
    assert!(trail.knows(0, 0), "the map in the pack wrote nothing down");
}

#[test]
fn the_map_fills_only_where_the_player_has_been() {
    let mut trail = Trail::default();
    trail.walk(0, 0, &with_map());
    assert!(trail.knows(SIGHT - CELL, 0), "the near ground was not filled in");
    // Twice the sight, in the same direction: never been there.
    assert!(!trail.knows(SIGHT * 2, 0), "land nobody walked to is on the map");
    assert!(!trail.knows(0, -SIGHT * 2));
    // ...and walking there fills it, and does not lose the first patch.
    trail.walk(SIGHT * 2, 0, &with_map());
    assert!(trail.knows(SIGHT * 2, 0));
    assert!(trail.knows(0, 0), "the walk forgot where it started");
}

#[test]
fn the_walk_fills_a_circle_and_not_a_square() {
    let mut trail = Trail::default();
    trail.walk(0, 0, &with_map());
    // Straight out is inside the circle; the same distance on both
    // axes at once is a corner, and a corner is a square's giveaway.
    let out = SIGHT - CELL;
    assert!(trail.knows(out, 0) && trail.knows(0, out));
    assert!(!trail.knows(out, out), "the cleared ground has corners");
}

#[test]
fn walking_the_same_ground_twice_adds_nothing() {
    let mut trail = Trail::default();
    let first = trail.walk(100, -100, &with_map());
    assert!(!first.is_empty());
    assert!(trail.walk(100, -100, &with_map()).is_empty(), "standing still grew the record");
    // One block over is the same cell and almost the same disc: a few
    // cells at the rim at most, never the whole disc again.
    let nudged = trail.walk(101, -100, &with_map());
    assert!(nudged.len() < first.len() / 4, "a step of one block redrew the circle");
}

#[test]
fn a_cell_west_of_the_origin_is_not_the_cell_east_of_it() {
    // Truncating division would put -1 and +1 in cell 0 together, and
    // the map would show a strip it had never been sent.
    assert_eq!(cell_of(-1, -1), (-1, -1));
    assert_eq!(cell_of(0, 0), (0, 0));
    assert_ne!(cell_of(-CELL, 0), cell_of(0, 0));
}

#[test]
fn a_mark_is_written_down_only_by_a_player_carrying_a_map() {
    let mut trail = Trail::default();
    assert!(trail.mark((10, 64, 10), MarkKind::Cairn, &without()).is_none());
    assert!(trail.marks().is_empty());
    assert!(trail.mark((10, 64, 10), MarkKind::Cairn, &with_map()).is_some());
    assert_eq!(trail.marks().len(), 1);
    // The same cell twice is one mark: the second placement is the
    // same heap of stones.
    assert!(trail.mark((10, 64, 10), MarkKind::Cairn, &with_map()).is_none());
    assert_eq!(trail.marks().len(), 1);
}

#[test]
fn a_mark_is_named_and_stays_named_and_can_be_rubbed_out() {
    let mut trail = Trail::default();
    trail.mark((1, 2, 3), MarkKind::Blaze, &with_map());
    assert!(trail.name_mark((1, 2, 3), "  the ford  "));
    assert_eq!(trail.marks()[0].name, "the ford", "the name kept its whitespace");
    assert!(!trail.name_mark((1, 2, 3), "the ford"), "naming it the same thing was a change");
    assert!(!trail.name_mark((9, 9, 9), "nowhere"), "a mark that is not there took a name");
    assert!(trail.forget_mark((1, 2, 3)));
    assert!(trail.marks().is_empty());
    assert!(!trail.forget_mark((1, 2, 3)));
}

#[test]
fn a_name_longer_than_the_map_can_draw_is_cut_to_what_fits() {
    let mut trail = Trail::default();
    trail.mark((0, 0, 0), MarkKind::Cairn, &with_map());
    trail.name_mark((0, 0, 0), &"я".repeat(MARK_NAME_CHARS * 3));
    assert_eq!(
        trail.marks()[0].name.chars().count(),
        MARK_NAME_CHARS,
        "a long name is cut by characters, never by bytes"
    );
}

#[test]
fn the_ground_under_a_mark_is_on_the_map_even_at_the_first_step() {
    // Otherwise the very first cairn of a new map is a mark floating on
    // black, because the walk that put it there had not been recorded
    // yet.
    let mut trail = Trail::default();
    trail.mark((500, 70, -500), MarkKind::Cairn, &with_map());
    assert!(trail.knows(500, -500));
}

#[test]
fn a_pebble_is_not_a_mark_and_a_cairn_is() {
    assert_eq!(MarkKind::of(BLOCK_CAIRN), Some(MarkKind::Cairn));
    assert_eq!(MarkKind::of(BLOCK_BLAZE), Some(MarkKind::Blaze));
    assert_eq!(MarkKind::of(BLOCK_PEBBLE), None);
}
