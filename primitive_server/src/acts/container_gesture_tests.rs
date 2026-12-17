use super::{container_move, shift_into_roles, Roles};
use primitive_shared::hearth::{Kind, FUEL_SLOT, INPUT_SLOTS, OUTPUT_SLOTS};
use primitive_shared::inventory::{filled_jug, jug_contents, quick_move_between, Inventory, Stack};
use primitive_shared::protocol::Side;
use primitive_shared::types::{
    BLOCK_COOKED_MEAT, BLOCK_COPPER_PICKAXE, BLOCK_DIRT, BLOCK_IRON_ORE, BLOCK_LEATHER, BLOCK_LOG,
    BLOCK_COAL, BLOCK_SEEDS, BLOCK_STICK, BLOCK_STONE,
};

const CAMPFIRE: Roles = Roles::Hearth(Kind::Campfire);

#[test]
fn withdrawing_from_a_jug_cannot_swap_an_oversized_stack_into_it() {
    use primitive_shared::inventory::{Portion, JUG_UNITS};
    use primitive_shared::types::BLOCK_GRAIN;
    let mut pack = Inventory::new();
    let mut vessel = Inventory::chest();
    pack.put_in_slot(0, Stack::new(BLOCK_GRAIN, JUG_UNITS + 1));
    vessel.put_in_slot(0, Stack::new(BLOCK_SEEDS, 5));
    assert!(!container_move(&mut pack, &mut vessel, Roles::Vessel, (Side::Chest, 0), (Side::Pack, 0), Portion::Whole));
    assert_eq!(vessel.count(BLOCK_SEEDS), 5);
    assert_eq!(pack.count(BLOCK_GRAIN), JUG_UNITS + 1);
}

#[test]
fn different_quality_food_cannot_be_swapped_into_the_output_tray() {
    let mut pack = Inventory::new();
    let mut fire = Inventory::chest();
    pack.put_in_slot(0, Stack::worn(BLOCK_COOKED_MEAT, 2, 1));
    fire.put_in_slot(OUTPUT_SLOTS.start, Stack::new(BLOCK_COOKED_MEAT, 3));
    assert!(!container_move(&mut pack, &mut fire, CAMPFIRE, (Side::Chest, OUTPUT_SLOTS.start), (Side::Pack, 0), primitive_shared::inventory::Portion::Whole));
    assert_eq!(fire.count(BLOCK_COOKED_MEAT), 3);
}

#[test]
fn a_worn_pick_shift_clicked_through_a_campfire_comes_back_as_worn_as_it_went() {
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::worn(BLOCK_COPPER_PICKAXE, 1, 150));
    let mut fire = Inventory::new();
    assert!(shift_into_roles(&mut pack, 0, &mut fire, CAMPFIRE), "the pick did not go in");
    let slot = INPUT_SLOTS
        .clone()
        .find(|&slot| fire.block_in(slot).is_some())
        .expect("the pick went into no ingredient slot");
    assert_eq!(fire.slots()[slot].unwrap().damage, 150, "the fire mended the pick");
    assert!(quick_move_between(&mut fire, slot, &mut pack));
    assert_eq!(pack.slots()[0].unwrap().damage, 150, "the pick came home new");
}

#[test]
fn a_jug_of_grain_shift_clicked_into_a_hearth_still_has_its_grain() {
    let mut pack = Inventory::new();
    pack.put_in_slot(0, filled_jug(BLOCK_SEEDS, 9));
    let mut fire = Inventory::new();
    assert!(shift_into_roles(&mut pack, 0, &mut fire, CAMPFIRE));
    let jug = fire.slots()[INPUT_SLOTS.start].expect("the jug went nowhere");
    assert_eq!(jug_contents(&jug), Some((BLOCK_SEEDS, 9)), "the grain was deleted");
}

#[test]
fn dragging_supper_out_of_a_hearth_onto_a_full_square_does_not_put_that_square_in_the_tray() {
    let mut fire = Inventory::new();
    fire.put_in_slot(OUTPUT_SLOTS.start, Stack::new(BLOCK_COOKED_MEAT, 2));
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_STICK, 5));
    container_move(&mut pack, &mut fire, CAMPFIRE, (Side::Chest, OUTPUT_SLOTS.start), (Side::Pack, 0), primitive_shared::inventory::Portion::Whole);
    assert_ne!(
        fire.block_in(OUTPUT_SLOTS.start),
        Some(BLOCK_STICK),
        "a stick was swapped into the output tray, which nothing may be put into"
    );
    assert_eq!(fire.total_items() + pack.total_items(), 7, "something was lost");
}

#[test]
fn rearranging_a_hearth_never_swaps_ore_into_the_fuel_slot() {
    let mut fire = Inventory::new();
    fire.put_in_slot(FUEL_SLOT, Stack::new(BLOCK_COAL, 3));
    fire.put_in_slot(INPUT_SLOTS.start, Stack::new(BLOCK_IRON_ORE, 2));
    let mut pack = Inventory::new();
    container_move(&mut pack, &mut fire, CAMPFIRE, (Side::Chest, FUEL_SLOT), (Side::Chest, INPUT_SLOTS.start), primitive_shared::inventory::Portion::Whole);
    assert_ne!(fire.block_in(FUEL_SLOT), Some(BLOCK_IRON_ORE), "ore was swapped into the fuel slot");
    // ...while a swap whose both halves are welcome still happens.
    fire.take_slot(INPUT_SLOTS.start);
    fire.put_in_slot(INPUT_SLOTS.start, Stack::new(BLOCK_LOG, 2));
    assert!(container_move(&mut pack, &mut fire, CAMPFIRE, (Side::Chest, FUEL_SLOT), (Side::Chest, INPUT_SLOTS.start), primitive_shared::inventory::Portion::Whole));
    assert_eq!(fire.block_in(FUEL_SLOT), Some(BLOCK_LOG));
}

#[test]
fn taking_leather_off_a_rack_onto_a_full_square_does_not_hang_that_square_on_the_rack() {
    use primitive_shared::rack::LEATHER_SLOT;
    let mut rack = Inventory::new();
    rack.put_in_slot(LEATHER_SLOT, Stack::new(BLOCK_LEATHER, 1));
    let mut pack = Inventory::new();
    pack.put_in_slot(3, Stack::new(BLOCK_STONE, 4));
    container_move(&mut pack, &mut rack, Roles::Rack(primitive_shared::rack::Trade::Skins), (Side::Chest, LEATHER_SLOT), (Side::Pack, 3), primitive_shared::inventory::Portion::Whole);
    assert_ne!(rack.block_in(LEATHER_SLOT), Some(BLOCK_STONE), "a stone was hung on the rack");
}

#[test]
fn a_chest_still_swaps_whatever_is_in_the_way() {
    let mut chest = Inventory::new();
    chest.put_in_slot(0, Stack::new(BLOCK_STONE, 4));
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_DIRT, 7));
    assert!(container_move(&mut pack, &mut chest, Roles::Chest, (Side::Chest, 0), (Side::Pack, 0), primitive_shared::inventory::Portion::Whole));
    assert_eq!(pack.block_in(0), Some(BLOCK_STONE));
    assert_eq!(chest.block_in(0), Some(BLOCK_DIRT));
}

/// **Square forty-five is a body's rucksack and nothing of a chest's.**
/// Asked of a container sixty long on purpose -- the length a body's
/// compartment gives it -- so the only thing that can refuse the chest
/// is the rule, not the length.
#[test]
fn a_chest_refuses_a_move_into_square_45_and_a_body_with_a_rucksack_takes_it() {
    let mut long = Inventory::body(true);
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_STONE, 4));
    assert!(!container_move(&mut pack, &mut long, Roles::Chest, (Side::Pack, 0), (Side::Chest, 45), primitive_shared::inventory::Portion::Whole));
    assert_eq!(long.block_in(45), None, "a chest took a square it does not have");

    assert!(container_move(&mut pack, &mut long, Roles::Body, (Side::Pack, 0), (Side::Chest, 45), primitive_shared::inventory::Portion::Whole));
    assert_eq!(long.block_in(45), Some(BLOCK_STONE));
    // ...and back out of it.
    assert!(container_move(&mut pack, &mut long, Roles::Body, (Side::Chest, 45), (Side::Pack, 2), primitive_shared::inventory::Portion::Whole));
    assert_eq!(pack.block_in(2), Some(BLOCK_STONE));

    // A body without a compartment has no square forty-five, and the
    // stone stays in the hand it was in.
    let mut bare = Inventory::body(false);
    assert!(!container_move(&mut pack, &mut bare, Roles::Body, (Side::Pack, 2), (Side::Chest, 45), primitive_shared::inventory::Portion::Whole));
    assert_eq!(pack.block_in(2), Some(BLOCK_STONE), "the stone went into a square that is not there");
}

/// **A finger's number crosses a container exactly, both ways and
/// within it**, and refuses a different block in the way rather than
/// swapping -- the half's rule, because it is the half with the number
/// said.
#[test]
fn a_said_number_moves_exactly_that_many_in_and_out_of_a_chest() {
    use primitive_shared::inventory::Portion;
    let mut chest = Inventory::new();
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_STONE, 20));
    assert!(container_move(&mut pack, &mut chest, Roles::Chest, (Side::Pack, 0), (Side::Chest, 3), Portion::Exactly(7)));
    assert_eq!((pack.count_in(0), chest.count_in(3)), (13, 7));
    assert!(container_move(&mut pack, &mut chest, Roles::Chest, (Side::Chest, 3), (Side::Pack, 9), Portion::Exactly(2)));
    assert_eq!((pack.count_in(9), chest.count_in(3)), (2, 5));
    assert!(container_move(&mut pack, &mut chest, Roles::Chest, (Side::Chest, 3), (Side::Chest, 4), Portion::Exactly(1)));
    assert_eq!((chest.count_in(3), chest.count_in(4)), (4, 1));
    assert!(container_move(&mut pack, &mut chest, Roles::Chest, (Side::Pack, 0), (Side::Pack, 1), Portion::Exactly(3)));
    assert_eq!((pack.count_in(0), pack.count_in(1)), (10, 3));
    chest.put_in_slot(8, Stack::new(BLOCK_DIRT, 1));
    assert!(!container_move(&mut pack, &mut chest, Roles::Chest, (Side::Pack, 0), (Side::Chest, 8), Portion::Exactly(3)));
    assert_eq!(pack.count(BLOCK_STONE) + chest.count(BLOCK_STONE), 20, "stone was made or lost");
}
