use primitive_shared::inventory::{
    Equipment, Inventory, Stack, BACKPACK_RANGE, BACKPACK_SLOTS, MAX_SLOTS, SLOTS,
};
use primitive_shared::types::{BLOCK_RUCKSACK, BLOCK_STONE};

/// **Putting a rucksack on is the one equip that changes how big the
/// pack is**, and taking it off is the one that can be refused for a
/// reason that is not "no room". Both halves are checked against the
/// same two calls the request handlers make, rather than against the
/// handlers themselves: those need a whole `Context`, a socket and a
/// world, and what is worth pinning here is the rule.
#[test]
fn a_rucksack_lends_ten_squares_and_takes_them_back_only_when_they_are_empty() {
    let mut pack = Inventory::new();
    let mut worn = Equipment::new();
    assert_eq!(pack.slots().len(), SLOTS);

    // On: the squares appear before anything looks for a home in
    // them -- see `equip_from_slot`.
    assert!(worn.wear(Stack::new(BLOCK_RUCKSACK, 1)).is_none());
    pack.open_backpack();
    assert_eq!(pack.slots().len(), MAX_SLOTS);
    assert_eq!(MAX_SLOTS - SLOTS, BACKPACK_SLOTS);

    // Something in it, and it stays on.
    pack.put_in_slot(BACKPACK_RANGE.start, Stack::new(BLOCK_STONE, 3));
    let mut trial = pack.clone();
    assert!(!trial.close_backpack(), "a loaded rucksack came off");

    // Emptied, and it comes off -- and the pack is back to the
    // body's own squares with nothing lost.
    pack.take_slot(BACKPACK_RANGE.start);
    pack.add(BLOCK_STONE, 3);
    assert!(pack.close_backpack());
    assert_eq!(pack.slots().len(), SLOTS);
    assert_eq!(pack.count(BLOCK_STONE), 3, "the stone went with the rucksack");
    assert!(worn.take(primitive_shared::equipment::Slot::Back).is_some());
}

/// **A player who died in a rucksack finds it packed as they packed
/// it.** Every square of the pack on the body's square of the same
/// number, every square of the rucksack in the body's compartment in
/// the same order, the rucksack itself among the body's things, and
/// nothing on the ground.
#[test]
fn a_body_keeps_a_rucksacks_contents_square_for_square() {
    use primitive_shared::inventory::{CORPSE_COMPARTMENT, CORPSE_SLOTS};
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_STICK};
    let mut pack = Inventory::new();
    pack.open_backpack();
    pack.put_in_slot(0, Stack::new(BLOCK_STONE, 9));
    pack.put_in_slot(SLOTS - 1, Stack::new(BLOCK_DIRT, 4));
    pack.put_in_slot(BACKPACK_RANGE.start, Stack::new(BLOCK_STICK, 3));
    pack.put_in_slot(BACKPACK_RANGE.start + 13, Stack::new(BLOCK_STONE, 7));
    pack.put_in_slot(MAX_SLOTS - 1, Stack::new(BLOCK_DIRT, 1));

    let (body, dropped) = super::body_from_pack(&pack, vec![Stack::new(BLOCK_RUCKSACK, 1)]);
    assert!(dropped.is_empty(), "something went on the ground: {dropped:?}");
    assert_eq!(body.slots().len(), CORPSE_SLOTS, "the body has no rucksack compartment");
    for square in 0..SLOTS {
        if square != 1 {
            assert_eq!(body.slots()[square], pack.slots()[square], "pack square {square} moved");
        }
    }
    for (offset, square) in BACKPACK_RANGE.enumerate() {
        assert_eq!(
            body.slots()[CORPSE_COMPARTMENT.start + offset],
            pack.slots()[square],
            "rucksack square {offset} moved"
        );
    }
    // The rucksack itself into the first free square of the body's
    // forty, not into its own compartment.
    assert_eq!(body.block_in(1), Some(BLOCK_RUCKSACK));
}

/// **The clothes go into the compartment when the body's forty are
/// full, and onto the ground only when both are.** See
/// `body_from_pack` for why the compartment beats the grass.
#[test]
fn a_garment_with_no_room_in_the_body_goes_to_its_rucksack_and_then_to_the_ground() {
    use primitive_shared::inventory::CORPSE_COMPARTMENT;
    use primitive_shared::types::BLOCK_IRON_HELM;
    let mut pack = Inventory::new();
    pack.open_backpack();
    for square in 0..SLOTS {
        pack.put_in_slot(square, Stack::new(BLOCK_STONE, 1));
    }
    let (body, dropped) = super::body_from_pack(&pack, vec![Stack::new(BLOCK_IRON_HELM, 1)]);
    assert!(dropped.is_empty());
    assert_eq!(body.block_in(CORPSE_COMPARTMENT.start), Some(BLOCK_IRON_HELM));

    // No rucksack: forty squares, all full, and the helmet is dropped
    // rather than deleted.
    let mut bare = Inventory::new();
    for square in 0..SLOTS {
        bare.put_in_slot(square, Stack::new(BLOCK_STONE, 1));
    }
    let (body, dropped) = super::body_from_pack(&bare, vec![Stack::new(BLOCK_IRON_HELM, 1)]);
    assert_eq!(body.slots().len(), primitive_shared::inventory::CHEST_SLOTS);
    assert_eq!(dropped.len(), 1, "the helmet went nowhere");
}
