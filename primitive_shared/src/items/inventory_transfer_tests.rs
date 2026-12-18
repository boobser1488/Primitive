use super::*;
use crate::types::{BLOCK_DIRT, BLOCK_STONE};

fn total(a: &Inventory, b: &Inventory) -> u32 {
    a.total_items() + b.total_items()
}

fn pack_and_chest() -> (Inventory, Inventory) {
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 20);
    (pack, Inventory::new())
}

#[test]
fn a_stack_moves_into_an_empty_chest_slot() {
    let (mut pack, mut chest) = pack_and_chest();
    assert!(move_between(&mut pack, 0, &mut chest, 5));
    assert_eq!(pack.total_items(), 0);
    assert_eq!(chest.count_in(5), 20);
}

#[test]
fn it_merges_onto_the_same_block_and_swaps_with_a_different_one() {
    let (mut pack, mut chest) = pack_and_chest();
    chest.put_in_slot(0, Stack::new(BLOCK_STONE, 5));
    assert!(move_between(&mut pack, 0, &mut chest, 0));
    assert_eq!(chest.count_in(0), 25, "the two stacks did not merge");
    assert_eq!(pack.total_items(), 0);

    // ...and a different block changes places rather than merging.
    let mut pack = Inventory::new();
    pack.add(BLOCK_DIRT, 7);
    assert!(move_between(&mut pack, 0, &mut chest, 0));
    assert_eq!(chest.block_in(0), Some(BLOCK_DIRT));
    assert_eq!(chest.count_in(0), 7);
    assert_eq!(pack.block_in(0), Some(BLOCK_STONE));
    assert_eq!(pack.count_in(0), 25);
}

#[test]
fn what_does_not_fit_goes_back_where_it_came_from() {
    // The moment that matters: the stack is out of the pack and the
    // chest slot is nearly full. Whatever is left has to land
    // somewhere, and the slot it came from is the only place it can.
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_STONE, MAX_STACK));
    let mut chest = Inventory::new();
    chest.put_in_slot(3, Stack::new(BLOCK_STONE, MAX_STACK - 4));
    let before = total(&pack, &chest);

    assert!(move_between(&mut pack, 0, &mut chest, 3));
    assert_eq!(chest.count_in(3), MAX_STACK, "the chest slot is not full");
    assert_eq!(pack.count_in(0), MAX_STACK - 4, "the remainder went missing");
    assert_eq!(total(&pack, &chest), before, "blocks were created or lost");
}

#[test]
fn half_a_stack_can_be_dealt_across() {
    let (mut pack, mut chest) = pack_and_chest();
    let before = total(&pack, &chest);
    assert!(split_between(&mut pack, 0, &mut chest, 0));
    assert_eq!(chest.count_in(0), 10);
    assert_eq!(pack.count_in(0), 10);
    assert_eq!(total(&pack, &chest), before);

    // A single block splits as itself rather than as nothing.
    let mut pack = Inventory::new();
    pack.add(BLOCK_DIRT, 1);
    assert!(split_between(&mut pack, 0, &mut chest, 1));
    assert_eq!(chest.count_in(1), 1);
    assert_eq!(pack.total_items(), 0);
}

#[test]
fn a_said_number_crosses_into_a_chest_exactly() {
    let (mut pack, mut chest) = pack_and_chest();
    let before = total(&pack, &chest);
    assert!(split_some_between(&mut pack, 0, &mut chest, 2, 7));
    assert_eq!(chest.count_in(2), 7);
    assert_eq!(pack.count_in(0), 13);
    assert!(split_some_between(&mut chest, 2, &mut pack, 5, 1));
    assert_eq!(pack.count_in(5), 1);
    assert_eq!(chest.count_in(2), 6);
    assert_eq!(total(&pack, &chest), before, "a split across invented or ate blocks");
}

#[test]
fn a_split_onto_a_different_block_is_refused_rather_than_swapped() {
    let (mut pack, mut chest) = pack_and_chest();
    chest.put_in_slot(0, Stack::new(BLOCK_DIRT, 3));
    assert!(!split_between(&mut pack, 0, &mut chest, 0));
    assert_eq!(pack.count_in(0), 20, "the pack changed on a refused split");
    assert_eq!(chest.count_in(0), 3);
}

#[test]
fn a_quick_move_fills_part_stacks_before_claiming_a_slot() {
    let (mut pack, mut chest) = pack_and_chest();
    chest.put_in_slot(4, Stack::new(BLOCK_STONE, MAX_STACK - 5));
    let before = total(&pack, &chest);
    assert!(quick_move_between(&mut pack, 0, &mut chest));
    assert_eq!(chest.count_in(4), MAX_STACK, "the part-stack was not topped up");
    // Five of the twenty topped that slot up; the other fifteen had
    // to claim one of their own.
    assert_eq!(chest.count_in(0), 15, "the rest did not follow it");
    assert_eq!(pack.total_items(), 0);
    assert_eq!(total(&pack, &chest), before);
}

#[test]
fn a_quick_move_into_a_full_chest_changes_nothing_at_all() {
    // The refusal has to be complete: a stack half-moved into a full
    // chest is a stack the player has to hunt for.
    let mut pack = Inventory::new();
    pack.add(BLOCK_DIRT, 30);
    let mut chest = Inventory::new();
    for slot in 0..SLOTS {
        chest.put_in_slot(slot, Stack::new(BLOCK_STONE, MAX_STACK));
    }
    let before = total(&pack, &chest);

    assert!(!quick_move_between(&mut pack, 0, &mut chest));
    assert_eq!(pack.count_in(0), 30, "the pack lost a stack to a full chest");
    assert_eq!(total(&pack, &chest), before);
}

#[test]
fn a_quick_move_that_only_half_fits_keeps_the_rest() {
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_DIRT, MAX_STACK));
    let mut chest = Inventory::new();
    // Every slot full of something else but one, which has room for
    // ten.
    for slot in 0..SLOTS {
        chest.put_in_slot(slot, Stack::new(BLOCK_STONE, MAX_STACK));
    }
    chest.take_slot(2);
    chest.put_in_slot(2, Stack::new(BLOCK_DIRT, MAX_STACK - 10));
    let before = total(&pack, &chest);

    assert!(quick_move_between(&mut pack, 0, &mut chest));
    assert_eq!(chest.count_in(2), MAX_STACK);
    assert_eq!(pack.count_in(0), MAX_STACK - 10, "the remainder was lost");
    assert_eq!(total(&pack, &chest), before);
}

#[test]
fn moving_from_an_empty_slot_or_off_the_end_does_nothing() {
    // These arrive from the wire: the slot index is whatever the
    // client said it was.
    let (mut pack, mut chest) = pack_and_chest();
    let before = total(&pack, &chest);
    assert!(!move_between(&mut pack, 7, &mut chest, 0), "moved nothing somewhere");
    assert!(!move_between(&mut pack, 9_999, &mut chest, 0));
    assert!(!move_between(&mut pack, 0, &mut chest, 9_999));
    assert!(!split_between(&mut pack, 0, &mut chest, 9_999));
    assert!(!quick_move_between(&mut pack, 9_999, &mut chest));
    assert_eq!(total(&pack, &chest), before);
    assert_eq!(pack.count_in(0), 20, "a refused move still moved something");
}

// ---- quality is a fact about the object, and a drag must not change it ----
//
// `quality.rs` promises that "two pieces of different quality do not
// stack, because `add_worn` merges only stacks whose `damage` matches" --
// and `add_worn` keeps that promise. The drag gestures do not: they merge
// on the block alone and keep the *target's* word, so the source's quality
// is overwritten by the target's. One fine loaf is enough to turn a whole
// stack of plain ones fine (more food a bite, `quality::nutrition_scale`,
// and slower to rot, `quality::keeping_chance`) -- a quality bench worked
// by dragging.

fn loaves(count: u32, quality: crate::quality::Quality) -> Stack {
    Stack::new(crate::types::BLOCK_BREAD, count).with_quality(quality)
}

/// How many of the loaves carried are marked finest.
fn finest_loaves(inventory: &Inventory) -> u32 {
    inventory
        .slots()
        .iter()
        .flatten()
        .filter(|s| s.quality() == crate::quality::Quality::FINEST)
        .map(|s| s.count)
        .sum()
}

#[test]
fn dragging_plain_loaves_onto_a_fine_one_does_not_make_them_all_fine() {
    use crate::quality::Quality;
    assert!(crate::quality::takes_quality(crate::types::BLOCK_BREAD), "the fixture needs a food that is judged");
    let mut pack = Inventory::new();
    pack.put_in_slot(0, loaves(1, Quality::FINEST));
    pack.put_in_slot(1, loaves(19, Quality::PLAIN));
    assert_eq!(finest_loaves(&pack), 1);

    pack.move_or_merge(1, 0);

    assert_eq!(finest_loaves(&pack), 1, "a drag made {} fine loaves out of one", finest_loaves(&pack));
}

#[test]
fn putting_plain_loaves_on_a_fine_one_in_a_chest_does_not_make_them_all_fine() {
    use crate::quality::Quality;
    let mut pack = Inventory::new();
    pack.put_in_slot(0, loaves(19, Quality::PLAIN));
    let mut chest = Inventory::chest();
    chest.put_in_slot(0, loaves(1, Quality::FINEST));

    move_between(&mut pack, 0, &mut chest, 0);

    let fine = finest_loaves(&pack) + finest_loaves(&chest);
    assert_eq!(fine, 1, "a move into a chest made {fine} fine loaves out of one");
}

#[test]
fn splitting_plain_loaves_onto_a_fine_one_does_not_make_them_fine() {
    use crate::quality::Quality;
    let mut pack = Inventory::new();
    pack.put_in_slot(0, loaves(1, Quality::FINEST));
    pack.put_in_slot(1, loaves(19, Quality::PLAIN));

    pack.split_some_into(1, 0, 10);

    assert_eq!(finest_loaves(&pack), 1, "a split made {} fine loaves out of one", finest_loaves(&pack));
}
