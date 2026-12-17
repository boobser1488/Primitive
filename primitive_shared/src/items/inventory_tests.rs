use super::*;

#[test]
fn armour_turns_a_blow_only_where_it_is_worn() {
    use crate::injury::Part;
    let mut equipment = Equipment::new();
    equipment.wear(Stack::new(crate::types::BLOCK_BRONZE_HELM, 1));
    let head = equipment.protection_on(Part::Head);
    assert!(head > 0.0, "a helm turned nothing on the head");
    assert_eq!(equipment.protection_on(Part::Torso), 0.0, "a helm covered the chest");
    assert_eq!(equipment.protection_on(Part::LeftLeg), 0.0, "a helm covered a leg");
    // ...and only the piece that was struck wears.
    equipment.wear(Stack::new(crate::types::BLOCK_BRONZE_CUIRASS, 1));
    let worn = equipment.take_a_blow_on(Part::Head);
    assert_eq!(worn.len(), 1, "a blow on the head wore the cuirass");
    assert_eq!(worn[0].0, crate::equipment::Slot::Head);
}
use crate::types::{BLOCK_DIRT, BLOCK_STONE};

#[test]
fn a_vessel_cannot_be_put_inside_itself_or_another_vessel() {
    use crate::types::{jug_of, BLOCK_JUG, BLOCK_SEEDS};
    use crate::body::Water;
    // The recursion guard is the pouring rule and nothing else, so it
    // is asserted where the rule is: an empty jug, a jug of grain and a
    // jug of water all have no room for a jug of any kind.
    for inside in [None, Some((BLOCK_SEEDS, 3))] {
        for vessel in [BLOCK_JUG, jug_of(Water::Fresh), jug_of(Water::Salt)] {
            assert_eq!(
                jug_room(inside, vessel),
                0,
                "{} went into a jug holding {inside:?}",
                crate::types::block_name(vessel)
            );
        }
    }
    // ...and through the set-down jug's own door as well.
    let mut pack = Inventory::new();
    pack.put_in_slot(0, filled_jug(BLOCK_SEEDS, 5));
    let mut store = Inventory::new();
    assert_eq!(pour_into_vessel(&mut pack, 0, &mut store), 0);
    assert!(store.is_empty(), "a jug was stored inside a jug");
    assert_eq!(jug_contents(&pack.slots()[0].unwrap()), Some((BLOCK_SEEDS, 5)));
}

#[test]
fn a_vessel_takes_loose_goods_up_to_its_measure_and_only_more_of_the_same() {
    use crate::types::{BLOCK_FLINT_FLAKE, BLOCK_RAW_MEAT, BLOCK_SEEDS};
    assert_eq!(jug_room(None, BLOCK_SEEDS), JUG_UNITS);
    assert_eq!(jug_room(Some((BLOCK_SEEDS, 10)), BLOCK_SEEDS), JUG_UNITS - 10);
    assert_eq!(jug_room(Some((BLOCK_SEEDS, JUG_UNITS)), BLOCK_SEEDS), 0);
    assert_eq!(jug_room(Some((BLOCK_SEEDS, 10)), BLOCK_FLINT_FLAKE), 0, "two kinds in one number");
    // Food stays out for the rot clock's sake -- see `types::pours`.
    assert_eq!(jug_room(None, BLOCK_RAW_MEAT), 0, "a jug became a larder that stops time");
}

#[test]
fn pouring_into_a_set_down_jug_leaves_what_does_not_fit_in_the_pack() {
    use crate::types::{BLOCK_FLINT_FLAKE, BLOCK_SEEDS};
    let mut pack = Inventory::new();
    pack.add(BLOCK_SEEDS, JUG_UNITS + 5);
    pack.add(BLOCK_FLINT_FLAKE, 3);
    let mut store = Inventory::new();

    assert_eq!(pour_into_vessel(&mut pack, 0, &mut store), JUG_UNITS);
    assert_eq!(vessel_store_contents(&store), Some((BLOCK_SEEDS, JUG_UNITS)));
    assert_eq!(pack.count(BLOCK_SEEDS), 5, "seeds were poured into the floor");

    // Full: nothing more of the same, and nothing of anything else.
    assert_eq!(pour_into_vessel(&mut pack, 0, &mut store), 0);
    assert_eq!(pour_into_vessel(&mut pack, 1, &mut store), 0);
    assert_eq!(pack.count(BLOCK_FLINT_FLAKE), 3);
}

#[test]
fn a_store_entry_no_jug_could_hold_is_not_read_as_what_a_jug_holds() {
    // A mod, or a save from a build with a bigger measure, can leave a
    // slot a jug never could have filled. It is neither contents nor
    // somewhere to pour more.
    use crate::types::{BLOCK_SEEDS, BLOCK_STONE_AXE};
    let mut store = Inventory::new();
    store.put_in_slot(VESSEL_SLOT, Stack::new(BLOCK_STONE_AXE, 1));
    assert_eq!(vessel_store_contents(&store), None);
    let mut pack = Inventory::new();
    pack.add(BLOCK_SEEDS, 4);
    assert_eq!(pour_into_vessel(&mut pack, 0, &mut store), 0, "seeds went in on top of an axe");
    assert_eq!(pack.count(BLOCK_SEEDS), 4);

    let mut too_much = Inventory::new();
    too_much.put_in_slot(VESSEL_SLOT, Stack::new(BLOCK_SEEDS, JUG_UNITS + 1));
    assert_eq!(vessel_store_contents(&too_much), None);
}

#[test]
fn what_went_into_a_jug_is_what_comes_back_out_of_it() {
    use crate::types::{BLOCK_GRAIN, BLOCK_JUG};
    for units in 1..=JUG_UNITS {
        let jug = filled_jug(BLOCK_GRAIN, units);
        assert_eq!(jug.block, BLOCK_JUG);
        assert_eq!(jug.count, 1, "a jug is one jug however full it is");
        assert_eq!(jug_contents(&jug), Some((BLOCK_GRAIN, units)));
    }
}

#[test]
fn a_jug_holds_no_more_than_it_holds() {
    use crate::types::BLOCK_SAND;
    // Clamped where it is written rather than checked at every call
    // site: a caller that has miscounted gets a full jug, not a jug
    // whose count reads back as something `jug_contents` refuses
    // and therefore as an empty one.
    assert_eq!(
        jug_contents(&filled_jug(BLOCK_SAND, JUG_UNITS * 4)),
        Some((BLOCK_SAND, JUG_UNITS))
    );
    assert_eq!(jug_contents(&filled_jug(BLOCK_SAND, 0)), None);
}

#[test]
fn nothing_but_a_jug_is_read_as_holding_anything() {
    use crate::types::{BLOCK_JUG_WATER, BLOCK_STONE_AXE};
    // A worn axe carries a number in exactly the field a jug's
    // contents live in, and reading it as contents would tell the
    // screen a half-spent axe was full of something.
    assert_eq!(jug_contents(&Stack::worn(BLOCK_STONE_AXE, 1, 40)), None);
    // A full jug of water says what it is in its *id*; the field is
    // spare there and must stay spare.
    assert_eq!(jug_contents(&Stack::new(BLOCK_JUG_WATER, 1)), None);
    assert_eq!(jug_contents(&Stack::new(BLOCK_STONE, 64)), None);
}

#[test]
fn a_jug_of_grain_weighs_the_grain_as_well_as_the_jug() {
    use crate::types::{block_weight, BLOCK_JUG, BLOCK_SAND};
    let empty = Stack::new(BLOCK_JUG, 1).weight();
    let full = filled_jug(BLOCK_SAND, JUG_UNITS).weight();
    assert!(
        (full - empty - block_weight(BLOCK_SAND) * JUG_UNITS as f32).abs() < 1e-4,
        "a jug was a hole in the load: {empty} empty, {full} full"
    );
}

#[test]
fn an_old_save_holding_a_lit_campfire_loads_a_campfire_and_a_burning_wall_loads_nothing() {
    use crate::types::{BLOCK_BURNING_LOG, BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT};
    let mut inventory = Inventory::new();
    inventory.put_in_slot(0, Stack::new(BLOCK_CAMPFIRE_LIT, 2));
    inventory.put_in_slot(1, Stack::new(BLOCK_BURNING_LOG, 5));
    inventory.sanitize();
    assert_eq!(inventory.slots()[0], Some(Stack::new(BLOCK_CAMPFIRE, 2)));
    assert_eq!(inventory.slots()[1], None);
}

#[test]
fn a_sanitised_jug_still_holds_what_it_held() {
    use crate::types::{BLOCK_ASH, BLOCK_JUG};
    // Every snapshot off the wire and every save off disk goes
    // through `sanitize`, which clears the wear on anything that
    // cannot wear out -- and a jug cannot. Forgetting that emptied
    // every jug in the game once a frame.
    let mut inventory = Inventory::new();
    inventory.put_in_slot(3, filled_jug(BLOCK_ASH, 5));
    inventory.sanitize();
    assert_eq!(inventory.block_in(3), Some(BLOCK_JUG));
    assert_eq!(
        jug_contents(&inventory.slots()[3].unwrap()),
        Some((BLOCK_ASH, 5))
    );

    // ...and a count off the end of the world is written back as a
    // plainly empty jug rather than left in the field. Clamping it
    // up to `JUG_UNITS` was the other option and it is worse: a
    // number nobody wrote is not evidence of sixteen units of ash,
    // and inventing goods out of a corrupt save is a stranger bug
    // than losing them.
    let mut wild = Inventory::new();
    wild.put_in_slot(0, Stack::worn(BLOCK_JUG, 1, (999 << 16) | BLOCK_ASH as u32));
    wild.sanitize();
    assert_eq!(jug_contents(&wild.slots()[0].unwrap()), None);
    // **`wear()` and not `damage`**: the top byte of that word is how
    // well the jug was thrown (`quality`) and was never part of its
    // contents, so clearing the contents must leave it exactly where
    // it is. This assertion read the raw word while `damage` had one
    // meaning; reading it raw now would be asserting that sanitising
    // a jug un-makes it.
    assert_eq!(
        wild.slots()[0].unwrap().wear(),
        0,
        "the nonsense was left in place"
    );
}

#[test]
fn quality_survives_a_save_round_trip() {
    use crate::quality::{Maker, Quality};
    use crate::types::BLOCK_STONE_PICKAXE;
    // A pick somebody made on a good day and has since swung a
    // hundred times: both facts in the one word, both of them out
    // the other side.
    let made = Maker::RESTED.judge(0.8);
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_STONE_PICKAXE, 1).with_quality(made));
    for _ in 0..100 {
        pack.wear_tool(0);
    }
    let before = pack.slots()[0].expect("the pick broke");

    // The two round trips an item actually makes: bincode is what
    // the wire, both container stores and the profile store all use.
    let bytes = bincode::serialize(&pack).expect("a pack that will not save");
    let mut back: Inventory = bincode::deserialize(&bytes).expect("a pack that will not load");
    // ...and `sanitize` is what every one of them runs on the way
    // in, which is the step that used to clear the whole word.
    back.sanitize();

    let after = back.slots()[0].expect("the pick did not come back");
    assert_eq!(after.quality(), made, "the save forgot how well it was made");
    assert_eq!(after.wear(), before.wear(), "the save forgot how worn it was");
    assert_eq!(after.life(), before.life(), "the pick came back a different pick");
    assert_ne!(made, Quality::PLAIN, "the test judged nothing");
}

#[test]
fn two_pieces_of_different_quality_do_not_become_one_stack() {
    use crate::quality::Quality;
    use crate::types::BLOCK_DRIED_MEAT;
    // The same rule food's ages live under, and the same reason: two
    // half-stacks made on different days are different things, and
    // merging them would be choosing which maker to forget.
    let fine = Quality::from_fraction(0.9);
    let poor = Quality::from_fraction(0.1);
    let mut pack = Inventory::new();
    for quality in [fine, poor] {
        let stack = Stack::new(BLOCK_DRIED_MEAT, 4).with_quality(quality);
        assert_eq!(pack.add_worn(stack.block, stack.count, stack.damage), 0);
    }
    let filled: Vec<_> = pack.slots().iter().flatten().collect();
    assert_eq!(filled.len(), 2, "the fine meat and the poor meat became one stack");
    // ...and the same quality does merge, or every loaf would be its
    // own square.
    let plain = Stack::new(BLOCK_DRIED_MEAT, 4).with_quality(fine);
    assert_eq!(pack.add_worn(plain.block, plain.count, plain.damage), 0);
    assert_eq!(pack.slots().iter().flatten().count(), 2, "two identical loaves took two squares");
}

#[test]
fn a_better_tool_lasts_longer_than_a_worse_one() {
    use crate::quality::Quality;
    use crate::types::BLOCK_STONE_PICKAXE;
    let swings = |quality: Quality| {
        let mut pack = Inventory::new();
        pack.put_in_slot(0, Stack::new(BLOCK_STONE_PICKAXE, 1).with_quality(quality));
        let mut count = 0;
        while pack.wear_tool(0) == Wear::Worn {
            count += 1;
            assert!(count < 100_000, "a pick that never wears out");
        }
        count
    };
    let fine = swings(Quality::from_fraction(1.0));
    let poor = swings(Quality::from_fraction(0.0));
    let unjudged = swings(Quality::PLAIN);
    assert!(fine > poor * 2, "a fine pick took {fine} swings and a poor one {poor}");
    // ...and an old pick out of an old chest is the pick it always
    // was: every multiplier in `quality` is one at the middle.
    assert!(poor < unjudged && unjudged < fine, "an unjudged pick is not the middle one");
}

#[test]
fn two_jugs_of_different_things_never_become_one() {
    use crate::types::{BLOCK_GRAIN, BLOCK_SAND};
    // The reason a jug stacks to one. Both are `BLOCK_JUG`, so
    // every merge in this file matches them by block -- and a merge
    // that succeeded would leave one slot, one `damage`, and one of
    // the two sets of contents gone.
    let mut inventory = Inventory::new();
    inventory.put_in_slot(0, filled_jug(BLOCK_GRAIN, 4));
    inventory.put_in_slot(1, filled_jug(BLOCK_SAND, 9));
    inventory.move_or_merge(0, 1);
    let mut seen: Vec<_> = inventory
        .slots()
        .iter()
        .flatten()
        .filter_map(jug_contents)
        .collect();
    seen.sort_unstable();
    assert_eq!(seen, vec![(BLOCK_SAND, 9), (BLOCK_GRAIN, 4)]);

    // ...and sorting, which folds part-stacks together, must not
    // fold them either.
    inventory.sort_all();
    let mut after: Vec<_> = inventory
        .slots()
        .iter()
        .flatten()
        .filter_map(jug_contents)
        .collect();
    after.sort_unstable();
    assert_eq!(after, seen);
}

// ---- the halved pack, and the rucksack that gives half of it back ----

#[test]
fn the_pack_is_all_belt_plus_storage_and_a_rucksack_is_half_of_it() {
    // See the note on `STORAGE_ROWS` for why forty. The relations are
    // what this pins, not the number: the belt is still the front of
    // the pack, and the pack is still a whole number of rows.
    let pack = Inventory::new();
    assert_eq!(pack.slots().len(), SLOTS);
    assert_eq!(SLOTS, 40, "the pack changed size without this test being read");
    assert_eq!(SLOTS % HOTBAR_SLOTS, 0, "the pack is not a whole number of rows");
    // In a `const` block: it is a relation between two constants,
    // and the build is where such a relation should fail. Clippy
    // says so too.
    const { assert!(SLOTS > HOTBAR_SLOTS, "there is no storage behind the belt") };
    assert_eq!(BACKPACK_SLOTS, SLOTS / 2, "a rucksack is half a pack");
}

#[test]
fn a_halved_pack_still_stacks_and_swaps_exactly_as_it_did() {
    // The whole of what halving must not change. A stack that
    // overflows claims the next square, a move onto the same block
    // merges, a move onto a different one swaps, and the last square
    // is as usable as the first.
    let mut pack = Inventory::new();
    assert_eq!(pack.add(BLOCK_STONE, MAX_STACK + 3), 0);
    assert_eq!(pack.count_in(0), MAX_STACK);
    assert_eq!(pack.count_in(1), 3);

    let last = SLOTS - 1;
    pack.put_in_slot(last, Stack::new(BLOCK_DIRT, 2));
    assert!(pack.move_or_merge(1, last), "a move onto a different block did nothing");
    assert_eq!(pack.block_in(last), Some(BLOCK_STONE), "the swap did not happen");
    assert_eq!(pack.block_in(1), Some(BLOCK_DIRT));

    pack.put_in_slot(2, Stack::new(BLOCK_STONE, 4));
    assert!(pack.move_or_merge(2, last), "a move onto the same block did nothing");
    assert_eq!(pack.count_in(last), 7, "the two stacks did not merge");
    assert_eq!(pack.count_in(2), 0);

    // ...and nothing has appeared past the end of it.
    assert_eq!(pack.slots().len(), SLOTS);
    assert!(!pack.backpack_open());
}

#[test]
fn the_rucksacks_squares_are_refused_until_a_rucksack_is_on() {
    // The rule the whole design rests on: the squares do not exist,
    // so every path that could touch them -- a move, a split, a
    // swap, a direct put -- fails its own bounds check. Nothing has
    // to remember to ask whether a rucksack is worn.
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 8);
    let first = BACKPACK_RANGE.start;
    assert!(pack.slots().get(first).is_none(), "a square that should not be there");
    assert!(!pack.move_or_merge(0, first), "a stone moved into a rucksack nobody is wearing");
    assert!(!pack.split_into(0, first), "half a stone went into thin air");
    pack.swap(0, first);
    assert_eq!(pack.block_in(0), Some(BLOCK_STONE), "the swap threw the stone away");
    assert_eq!(pack.put_in_slot(first, Stack::new(BLOCK_DIRT, 1)).map(|s| s.count), Some(1),
        "a put past the end swallowed the stack instead of handing it back");
    assert_eq!(pack.count(BLOCK_STONE), 8);

    // ...and with one on, the same square takes the same stone.
    pack.open_backpack();
    assert!(pack.backpack_open());
    assert_eq!(pack.slots().len(), MAX_SLOTS);
    assert!(pack.move_or_merge(0, first), "a worn rucksack still refused a stack");
    assert_eq!(pack.block_in(first), Some(BLOCK_STONE));
}

#[test]
fn a_rucksack_with_anything_in_it_cannot_be_taken_off() {
    // Every other answer loses a stack -- see `close_backpack`, which
    // argues the three that were rejected.
    let mut pack = Inventory::new();
    pack.open_backpack();
    pack.put_in_slot(BACKPACK_RANGE.start, Stack::new(BLOCK_STONE, 1));
    assert!(!pack.close_backpack(), "a full rucksack came off");
    assert_eq!(pack.slots().len(), MAX_SLOTS, "it shortened the pack anyway");
    assert_eq!(pack.block_in(BACKPACK_RANGE.start), Some(BLOCK_STONE));

    pack.take_slot(BACKPACK_RANGE.start);
    assert!(pack.close_backpack(), "an empty rucksack would not come off");
    assert_eq!(pack.slots().len(), SLOTS);
    // ...and taking off what is already off is not an error.
    assert!(pack.close_backpack());
}

#[test]
fn tidying_never_carries_a_stack_across_the_rucksacks_seam() {
    // One pass over everything above the belt would empty the
    // rucksack into the pack, or fill it from the pack, depending
    // only on how much there was -- and the first of those makes the
    // rucksack impossible to take off for no reason a player can
    // see. See `sort_storage`.
    let mut pack = Inventory::new();
    pack.open_backpack();
    pack.put_in_slot(HOTBAR_SLOTS, Stack::new(BLOCK_STONE, 2));
    pack.put_in_slot(HOTBAR_SLOTS + 4, Stack::new(BLOCK_STONE, 3));
    pack.put_in_slot(BACKPACK_RANGE.start + 2, Stack::new(BLOCK_DIRT, 1));
    assert!(pack.sort_storage());
    assert_eq!(pack.count_in(HOTBAR_SLOTS), 5, "the pack's own part-stacks did not fold");
    assert_eq!(
        pack.slots()[SLOTS..].iter().flatten().count(),
        1,
        "the sort moved something across the seam"
    );
    assert_eq!(pack.block_in(BACKPACK_RANGE.start), Some(BLOCK_DIRT), "the rucksack did not fold");
}

#[test]
fn a_pack_off_the_wire_keeps_a_rucksacks_squares_and_a_chests_forty() {
    // `sanitize` runs over every container in the game -- a pack, a
    // chest, a hearth, a rack -- and the flat `resize(SLOTS)` it used
    // to do became "delete the back half of every chest in the
    // world" the day the pack was halved.
    let mut worn = Inventory::new();
    worn.open_backpack();
    worn.put_in_slot(MAX_SLOTS - 1, Stack::new(BLOCK_STONE, 1));
    worn.sanitize();
    assert_eq!(worn.slots().len(), MAX_SLOTS, "a rucksack was emptied by a round trip");
    assert_eq!(worn.block_in(MAX_SLOTS - 1), Some(BLOCK_STONE));

    let mut chest = Inventory::chest();
    chest.put_in_slot(CHEST_SLOTS - 1, Stack::new(BLOCK_DIRT, 1));
    chest.sanitize();
    assert_eq!(chest.slots().len(), CHEST_SLOTS, "a chest shrank to a pack");
    assert_eq!(chest.block_in(CHEST_SLOTS - 1), Some(BLOCK_DIRT));

    // A short one out of an older save is padded, which is what the
    // resize was written for in the first place.
    let mut old: Inventory = bincode::deserialize(&bincode::serialize(&vec![None::<Stack>; 5]).unwrap())
        .map(|slots: Vec<Option<Stack>>| {
            let mut i = Inventory::new();
            for (slot, stack) in slots.into_iter().enumerate() {
                if let Some(stack) = stack {
                    i.put_in_slot(slot, stack);
                }
            }
            i
        })
        .expect("a list of empty slots is a readable inventory");
    old.sanitize();
    assert_eq!(old.slots().len(), SLOTS);
}

/// **The body's rucksack is kept apart by the tidy button too.** One
/// pass over sixty squares folds the compartment's stone into the
/// body's, and then the rucksack a player walks back for is empty and
/// its contents are somewhere in the forty.
#[test]
fn tidying_a_body_leaves_its_rucksack_on_its_own_side_of_the_seam() {
    let mut body = Inventory::body(true);
    assert!(body.has_compartment());
    assert!(!Inventory::chest().has_compartment());
    body.put_in_slot(3, Stack::new(BLOCK_STONE, 5));
    body.put_in_slot(CORPSE_COMPARTMENT.start + 7, Stack::new(BLOCK_STONE, 2));
    body.sort_all();
    assert_eq!(body.slots().len(), CORPSE_SLOTS);
    let compartment: u32 = CORPSE_COMPARTMENT.map(|s| body.count_in(s)).sum();
    assert_eq!(compartment, 2, "the rucksack was tipped into the body");

    // ...and a sanitize on load keeps all sixty.
    body.sanitize();
    assert_eq!(body.slots().len(), CORPSE_SLOTS, "a load emptied a dead player's rucksack");
}

#[test]
fn a_forty_square_save_is_folded_into_the_pack_it_now_has() {
    // The one save shape that needs `fit_to_backpack`: one written
    // when a player could carry forty squares. What fits is kept and
    // what does not comes back to the caller rather than being
    // dropped here.
    let mut old = Inventory::chest();
    old.put_in_slot(CHEST_SLOTS - 1, Stack::new(BLOCK_STONE, 4));
    let lost = old.fit_to_backpack(false);
    assert!(lost.is_empty(), "a nearly empty pack lost something");
    assert_eq!(old.slots().len(), SLOTS);
    assert_eq!(old.count(BLOCK_STONE), 4, "the stack past the end went nowhere");

    // ...and with a rucksack on, there is room for ten more of them.
    let mut worn = Inventory::chest();
    worn.put_in_slot(CHEST_SLOTS - 1, Stack::new(BLOCK_DIRT, 1));
    assert!(worn.fit_to_backpack(true).is_empty());
    assert_eq!(worn.slots().len(), MAX_SLOTS);
}

#[test]
fn a_rucksack_is_worn_on_the_back_and_is_not_a_garment() {
    use crate::equipment::{garment, is_wearable, slot_of, Slot};
    use crate::types::BLOCK_RUCKSACK;
    assert_eq!(slot_of(BLOCK_RUCKSACK), Some(Slot::Back));
    assert!(is_wearable(BLOCK_RUCKSACK));
    // ...and it stops nothing, keeps nothing in and sheds no rain,
    // which is what keeps it out of `body`'s heat balance and out of
    // the combat maths.
    assert!(garment(BLOCK_RUCKSACK).is_none(), "a bag got into the garment table");
    let mut worn = Equipment::new();
    assert!(worn.wear(Stack::new(BLOCK_RUCKSACK, 1)).is_none());
    assert_eq!(worn.in_slot(Slot::Back).map(|s| s.block), Some(BLOCK_RUCKSACK));
    assert_eq!(worn.worn().pieces, 0, "a rucksack counted as a piece of a set");
    assert_eq!(worn.worn().insulation, 0.0);
    assert_eq!(worn.worn().protection, 0.0);
}

#[test]
fn a_new_inventory_is_empty() {
    let inventory = Inventory::new();
    assert!(inventory.is_empty());
    assert_eq!(inventory.slots().len(), SLOTS);
    for slot in 0..SLOTS {
        assert_eq!(inventory.block_in(slot), None);
    }
}

#[test]
fn slots_are_claimed_in_pickup_order_and_topped_up_first() {
    let mut inventory = Inventory::new();
    assert_eq!(inventory.add(BLOCK_STONE, 1), 0);
    assert_eq!(inventory.block_in(0), Some(BLOCK_STONE));
    assert_eq!(inventory.block_in(1), None);

    assert_eq!(inventory.add(BLOCK_DIRT, 1), 0);
    assert_eq!(inventory.block_in(1), Some(BLOCK_DIRT));

    // More stone stacks where it already is.
    inventory.add(BLOCK_STONE, 5);
    assert_eq!(inventory.count_in(0), 6);
    assert_eq!(inventory.block_in(2), None);
}

#[test]
fn a_stack_spills_into_the_next_slot_rather_than_being_capped() {
    let mut inventory = Inventory::new();
    assert_eq!(inventory.add(BLOCK_DIRT, MAX_STACK + 50), 0);
    assert_eq!(inventory.count(BLOCK_DIRT), MAX_STACK + 50);
    assert_eq!(inventory.count_in(0), MAX_STACK);
    assert_eq!(inventory.count_in(1), 50);
}

#[test]
fn what_does_not_fit_is_reported_rather_than_swallowed() {
    // The caller has to be able to leave the remainder in the world.
    // Silently eating it is how items disappear.
    let mut inventory = Inventory::new();
    let capacity = SLOTS as u32 * MAX_STACK;
    let left = inventory.add(BLOCK_STONE, capacity + 40);
    assert_eq!(left, 40, "the overflow was lost instead of reported");
    assert_eq!(inventory.count(BLOCK_STONE), capacity);
}

#[test]
fn taking_the_last_of_a_stack_frees_its_slot() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_DIRT, 1);
    assert!(inventory.take_one(BLOCK_DIRT));
    assert_eq!(inventory.block_in(0), None);
    assert!(!inventory.take_one(BLOCK_DIRT), "took from an empty inventory");
}

#[test]
fn taking_exactly_is_all_or_nothing() {
    // Crafting consumes several ingredients; a partial take would
    // leave the player short with nothing to show for it.
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 3);
    assert!(!inventory.take_exact(BLOCK_STONE, 4), "took more than it had");
    assert_eq!(inventory.count(BLOCK_STONE), 3, "a refused take still removed some");
    assert!(inventory.take_exact(BLOCK_STONE, 3));
    assert_eq!(inventory.count(BLOCK_STONE), 0);
}

#[test]
fn taking_exactly_drains_across_several_slots() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, MAX_STACK + 10);
    assert!(inventory.take_exact(BLOCK_STONE, MAX_STACK + 5));
    assert_eq!(inventory.count(BLOCK_STONE), 5);
}

#[test]
fn room_is_measured_across_partial_stacks_and_empty_slots() {
    let mut inventory = Inventory::new();
    assert!(inventory.has_room_for(BLOCK_STONE, SLOTS as u32 * MAX_STACK));
    assert!(!inventory.has_room_for(BLOCK_STONE, SLOTS as u32 * MAX_STACK + 1));

    // Fill everything with something else, leaving one part-stack.
    for _ in 0..SLOTS {
        inventory.add(BLOCK_DIRT, MAX_STACK);
    }
    inventory.take_from(0, 5);
    assert!(inventory.has_room_for(BLOCK_DIRT, 5));
    assert!(!inventory.has_room_for(BLOCK_DIRT, 6));
    assert!(!inventory.has_room_for(BLOCK_STONE, 1), "no slot is free for a new kind");
}

#[test]
fn weight_follows_what_is_carried() {
    let mut inventory = Inventory::new();
    assert_eq!(inventory.total_weight(), 0.0);
    inventory.add(BLOCK_STONE, 10);
    let expected = block_weight(BLOCK_STONE) * 10.0;
    assert!((inventory.total_weight() - expected).abs() < 1e-3);
}

#[test]
fn swapping_moves_stacks_without_changing_anything_else() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 5);
    let weight = inventory.total_weight();

    inventory.swap(0, SLOTS - 1);
    assert_eq!(inventory.block_in(SLOTS - 1), Some(BLOCK_STONE));
    assert_eq!(inventory.block_in(0), None);
    assert_eq!(inventory.total_weight(), weight);

    // Indices off the end arrive from the network; they must not
    // panic and must not do anything.
    inventory.swap(0, 9_999);
    inventory.swap(9_999, 0);
    assert_eq!(inventory.count(BLOCK_STONE), 5);
}

#[test]
fn moving_onto_the_same_block_merges_instead_of_swapping() {
    // The commonest gesture in the screen. Swapping two part-stacks
    // of stone leaves the player doing it again with the same
    // result, forever.
    // Built by hand: `add` tops up what is already there, so it
    // cannot produce the two separate part-stacks this is about.
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE, 7));
    inventory.slots[3] = Some(Stack::new(BLOCK_STONE, 5));

    assert!(inventory.move_or_merge(0, 3));
    assert_eq!(inventory.count_in(3), 12);
    assert_eq!(inventory.block_in(0), None, "the emptied slot was not released");
}

#[test]
fn a_merge_into_a_nearly_full_stack_tops_it_up_and_leaves_the_rest() {
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE, 10));
    inventory.slots[5] = Some(Stack::new(BLOCK_STONE, MAX_STACK - 2));

    assert!(inventory.move_or_merge(0, 5));
    assert_eq!(inventory.count_in(5), MAX_STACK);
    assert_eq!(inventory.count_in(0), 8, "the overflow was lost");
}

#[test]
fn moving_onto_a_different_block_still_swaps() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 5);
    inventory.add(BLOCK_DIRT, 3);
    assert!(inventory.move_or_merge(0, 1));
    assert_eq!(inventory.block_in(0), Some(BLOCK_DIRT));
    assert_eq!(inventory.block_in(1), Some(BLOCK_STONE));
}

#[test]
fn a_move_that_cannot_change_anything_says_so() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, MAX_STACK);
    inventory.add(BLOCK_STONE, MAX_STACK);
    assert!(!inventory.move_or_merge(0, 1), "two full stacks reported a merge");
    assert!(!inventory.move_or_merge(2, 3), "moving nothing reported a move");
    assert!(!inventory.move_or_merge(0, 0));
    // Off the end: these arrive from the network.
    assert!(!inventory.move_or_merge(0, 9_999));
    assert!(!inventory.move_or_merge(9_999, 0));
    assert_eq!(inventory.count(BLOCK_STONE), MAX_STACK * 2, "blocks changed anyway");
}

#[test]
fn splitting_leaves_half_behind() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 5);
    assert!(inventory.split_into(0, 7));
    assert_eq!(inventory.count_in(7), 3);
    assert_eq!(inventory.count_in(0), 2);
    assert_eq!(inventory.count(BLOCK_STONE), 5, "splitting invented or ate blocks");
}

#[test]
fn splitting_a_single_block_moves_it_rather_than_doing_nothing() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_DIRT, 1);
    assert!(inventory.split_into(0, 4));
    assert_eq!(inventory.count_in(4), 1);
    assert_eq!(inventory.block_in(0), None);
}

#[test]
fn splitting_onto_another_block_is_refused_rather_than_swapping() {
    // A gesture that sometimes splits and sometimes swaps is one the
    // player cannot aim.
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 6);
    inventory.add(BLOCK_DIRT, 6);
    assert!(!inventory.split_into(0, 1));
    assert_eq!(inventory.count_in(0), 6);
    assert_eq!(inventory.count_in(1), 6);
}

#[test]
fn a_said_number_is_split_off_exactly_and_nothing_is_invented() {
    // The finger's split: any number, not only the half. One, a
    // handful, all but one, more than there are -- and every time the
    // two squares add up to what was there.
    for (wanted, moved) in [(1, 1), (3, 3), (11, 11), (12, 12), (40, 12)] {
        let mut inventory = Inventory::new();
        inventory.add(BLOCK_STONE, 12);
        assert!(inventory.split_some_into(0, 7, wanted));
        assert_eq!(inventory.count_in(7), moved, "asked for {wanted}");
        assert_eq!(inventory.count_in(0), 12 - moved, "asked for {wanted}");
        assert_eq!(inventory.count(BLOCK_STONE), 12, "a split of {wanted} changed the total");
    }
    // Nothing asked for is nothing moved, and a different block in the
    // way is refused rather than swapped, exactly as the half is.
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 12);
    assert!(!inventory.split_some_into(0, 7, 0));
    inventory.slots[3] = Some(Stack::new(BLOCK_DIRT, 2));
    assert!(!inventory.split_some_into(0, 3, 4));
    assert_eq!(inventory.count_in(0), 12);
}

#[test]
fn a_portion_is_never_more_than_the_stack() {
    assert_eq!(Portion::Whole.of(9), 9);
    assert_eq!(Portion::Half.of(9), 5, "half is rounded up");
    assert_eq!(Portion::Half.of(1), 1, "the half of one is the one");
    assert_eq!(Portion::Exactly(3).of(9), 3);
    assert_eq!(Portion::Exactly(30).of(9), 9);
}

#[test]
fn splitting_onto_the_same_block_tops_it_up() {
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE, 3));
    inventory.slots[2] = Some(Stack::new(BLOCK_STONE, 8));
    assert!(inventory.split_into(2, 0));
    assert_eq!(inventory.count_in(0), 3 + 4);
    assert_eq!(inventory.count_in(2), 4);
}

#[test]
fn a_quick_move_crosses_between_the_bar_and_the_pile() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 5); // slot 0, on the bar

    assert!(inventory.quick_move(0));
    assert_eq!(inventory.block_in(0), None, "it stayed on the bar");
    assert_eq!(inventory.block_in(HOTBAR_SLOTS), Some(BLOCK_STONE));

    // ...and back again.
    assert!(inventory.quick_move(HOTBAR_SLOTS));
    assert_eq!(inventory.block_in(0), Some(BLOCK_STONE));
    assert_eq!(inventory.block_in(HOTBAR_SLOTS), None);
}

#[test]
fn a_quick_move_merges_rather_than_claiming_a_second_slot() {
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE, 6));
    // A part-stack of the same block already waiting in storage.
    inventory.slots[HOTBAR_SLOTS] = Some(Stack::new(BLOCK_STONE, 4));

    assert!(inventory.quick_move(0));
    assert_eq!(inventory.count_in(HOTBAR_SLOTS), 10);
    assert_eq!(inventory.block_in(0), None);
    assert_eq!(
        inventory.count(BLOCK_STONE),
        10,
        "a quick move changed how much was carried"
    );
}

#[test]
fn a_quick_move_with_nowhere_to_go_leaves_everything_alone() {
    let mut inventory = Inventory::new();
    // Every storage slot full of something else entirely.
    for slot in HOTBAR_SLOTS..SLOTS {
        inventory.slots[slot] = Some(Stack::new(BLOCK_DIRT, MAX_STACK));
    }
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE, 3));

    assert!(!inventory.quick_move(0), "it claimed a slot that was not free");
    assert_eq!(inventory.count_in(0), 3);
    assert!(!inventory.quick_move(SLOTS), "an index off the end did something");
}

#[test]
fn tidying_folds_part_stacks_together_and_leaves_the_bar_alone() {
    let mut inventory = Inventory::new();
    // A deliberate arrangement on the bar...
    inventory.add(BLOCK_DIRT, 1);
    inventory.swap(0, 4);
    let bar: Vec<Option<Stack>> = inventory.slots()[..HOTBAR_SLOTS].to_vec();

    // ...and a mess behind it: three part-stacks with a gap in them.
    for (offset, count) in [(0usize, 3u32), (2, 4), (5, 5)] {
        inventory.slots[HOTBAR_SLOTS + offset] = Some(Stack::new(BLOCK_STONE, count));
    }

    assert!(inventory.sort_storage());
    assert_eq!(inventory.slots()[..HOTBAR_SLOTS], bar[..], "the bar was rearranged");
    assert_eq!(inventory.count_in(HOTBAR_SLOTS), 12, "part-stacks were not folded");
    for slot in (HOTBAR_SLOTS + 1)..SLOTS {
        assert_eq!(inventory.block_in(slot), None, "slot {slot} was left occupied");
    }
    assert!(!inventory.sort_storage(), "tidying a tidy pile reported a change");
}

#[test]
fn tidying_never_loses_anything() {
    let mut inventory = Inventory::new();
    for slot in HOTBAR_SLOTS..SLOTS {
        let block = if slot % 2 == 0 { BLOCK_STONE } else { BLOCK_DIRT };
        inventory.slots[slot] = Some(Stack::new(block, MAX_STACK - 7));
    }
    let stone = inventory.count(BLOCK_STONE);
    let dirt = inventory.count(BLOCK_DIRT);

    inventory.sort_storage();
    assert_eq!(inventory.count(BLOCK_STONE), stone);
    assert_eq!(inventory.count(BLOCK_DIRT), dirt);
    for slot in inventory.slots().iter().flatten() {
        assert!(slot.count <= MAX_STACK, "tidying built an oversized stack");
        assert!(slot.count > 0, "tidying left an empty stack in a slot");
    }
}

// ---- tools do not stack ----

/// Every way a slot can be filled, checked against a tool.
///
/// Thirteen call sites used to say `MAX_STACK` and every one of them
/// was a way to end up with a slot holding a hundred and twenty-eight
/// axes. A test per path is the only thing that keeps the next one
/// honest.
#[test]
fn a_tool_never_stacks_however_it_arrives_in_a_slot() {
    use crate::types::{stack_limit, BLOCK_STONE_AXE, BLOCK_STONE};
    assert_eq!(stack_limit(BLOCK_STONE_AXE), 1);
    assert_eq!(stack_limit(BLOCK_STONE), MAX_STACK);

    // ...picked up.
    let mut inventory = Inventory::new();
    assert_eq!(inventory.add(BLOCK_STONE_AXE, 5), 0, "five axes did not fit at all");
    for slot in inventory.slots().iter().flatten() {
        assert_eq!(slot.count, 1, "a slot holds more than one axe");
    }
    assert_eq!(inventory.count(BLOCK_STONE_AXE), 5);

    // ...put straight into a slot, as a chest screen does.
    let mut inventory = Inventory::new();
    let left = inventory.put_in_slot(0, Stack::new(BLOCK_STONE_AXE, 4));
    assert_eq!(inventory.count_in(0), 1);
    assert_eq!(left.map(|s| s.count), Some(3), "the rest was swallowed");

    // ...dragged onto another one, which is a gesture with nothing
    // to do: an axe on an axe leaves an axe in each slot.
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE_AXE, 1));
    inventory.slots[1] = Some(Stack::new(BLOCK_STONE_AXE, 1));
    assert!(!inventory.move_or_merge(0, 1));
    assert_eq!(inventory.count_in(1), 1, "two axes merged into one slot");
    assert_eq!(inventory.count_in(0), 1);

    // ...and dragged onto a *different* block, which still swaps.
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE_AXE, 1));
    inventory.slots[1] = Some(Stack::new(BLOCK_STONE, 4));
    assert!(inventory.move_or_merge(0, 1));
    assert_eq!(inventory.block_in(1), Some(BLOCK_STONE_AXE));

    // ...shift-clicked across the pack.
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE_AXE, 1));
    inventory.slots[HOTBAR_SLOTS] = Some(Stack::new(BLOCK_STONE_AXE, 1));
    inventory.quick_move(0);
    assert!(
        inventory.slots().iter().flatten().all(|s| s.count == 1),
        "a quick move stacked two tools"
    );

    // ...and tidied.
    let mut inventory = Inventory::new();
    for slot in HOTBAR_SLOTS..HOTBAR_SLOTS + 3 {
        inventory.slots[slot] = Some(Stack::new(BLOCK_STONE_AXE, 1));
    }
    inventory.sort_storage();
    assert_eq!(inventory.count(BLOCK_STONE_AXE), 3, "tidying lost a tool");
    assert!(
        inventory.slots().iter().flatten().all(|s| s.count == 1),
        "tidying stacked three axes into one slot"
    );
}

#[test]
fn a_tool_wears_out_and_then_is_gone() {
    use crate::types::{tool_durability, BLOCK_STONE_AXE, BLOCK_STONE};
    let total = tool_durability(BLOCK_STONE_AXE).expect("an axe wears out");
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE_AXE, 1);

    for swing in 1..total {
        assert_eq!(inventory.wear_tool(0), Wear::Worn, "swing {swing}");
    }
    let nearly = inventory.slots()[0].expect("still an axe");
    assert!(nearly.condition() < 0.05, "a nearly dead axe read as {}", nearly.condition());

    assert_eq!(inventory.wear_tool(0), Wear::Broke, "the last swing");
    assert!(inventory.block_in(0).is_none(), "a broken tool stayed in the slot");

    // ...and nothing else in the game wears at all.
    let mut rocks = Inventory::new();
    rocks.add(BLOCK_STONE, 4);
    assert_eq!(rocks.wear_tool(0), Wear::None);
    assert_eq!(rocks.count(BLOCK_STONE), 4);
    assert_eq!(rocks.wear_tool(37), Wear::None, "a slot off the end is not a panic");
}

#[test]
fn a_wad_of_fibre_burns_for_forty_five_seconds_and_not_a_tick_longer() {
    // The number the player was promised, checked against the
    // counter that actually spends it. These are two different
    // units -- seconds and hundredths -- and the whole reason
    // `TORCH_LIFE` exists is that they must not drift apart.
    use crate::types::{BLOCK_TORCH_LIT, BLOCK_TORCH_SPENT, TORCH_LIFE, TORCH_SECONDS};
    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH_LIT, 1);

    // A twenty-hertz server: five hundredths a tick, which is what
    // the tick loop hands in.
    let per_tick = 5;
    let ticks = (TORCH_LIFE / per_tick) as usize;
    for tick in 0..ticks - 1 {
        assert_eq!(
            pack.burn_torch(0, per_tick),
            TorchBurn::Burning,
            "the torch went out on tick {tick} of {ticks}"
        );
    }
    assert_eq!(pack.burn_torch(0, per_tick), TorchBurn::WentOut);
    assert_eq!(
        ticks as f32 / 20.0,
        TORCH_SECONDS,
        "the counter and the promise are different lengths of time"
    );
    // ...and it burns for that long whatever the tick rate is,
    // which is the other half of counting in hundredths of a second
    // rather than in ticks.
    let mut slow = Inventory::new();
    slow.add(BLOCK_TORCH_LIT, 1);
    let per_slow_tick = 20; // five hertz
    for _ in 0..(TORCH_LIFE / per_slow_tick) - 1 {
        assert_eq!(slow.burn_torch(0, per_slow_tick), TorchBurn::Burning);
    }
    assert_eq!(slow.burn_torch(0, per_slow_tick), TorchBurn::WentOut);
    assert_eq!(slow.block_in(0), Some(BLOCK_TORCH_SPENT));
}

#[test]
fn a_twist_of_grass_burns_minutes_and_a_tarred_wad_an_evening() {
    use crate::types::{BLOCK_TORCH, BLOCK_TORCH_LIT, TARRED, TARRED_TORCH_SECONDS, TORCH_SECONDS};
    // Two and a half minutes and fifteen: the cheap light and the one
    // worth rendering fat for.
    assert!((120.0..=180.0).contains(&TORCH_SECONDS), "a fibre torch burns {TORCH_SECONDS} s");
    assert!((720.0..=1200.0).contains(&TARRED_TORCH_SECONDS), "a tarred torch burns {TARRED_TORCH_SECONDS} s");
    let burns_for = |unlit: crate::types::BlockId| {
        let mut pack = Inventory::new();
        pack.add(unlit, 1);
        assert!(pack.light_torch(0, BLOCK_TORCH_LIT));
        let mut seconds = 0.0;
        while pack.burn_torch(0, 100) == TorchBurn::Burning {
            seconds += 1.0;
        }
        seconds + 1.0
    };
    assert_eq!(burns_for(BLOCK_TORCH), TORCH_SECONDS, "a fibre torch did not burn its own wad");
    assert_eq!(burns_for(BLOCK_TORCH | TARRED), TARRED_TORCH_SECONDS, "lit, the tar was forgotten");
    // ...and the rain is out of the question only under a roof: the
    // caller asks only while it is reaching the player.
    use crate::types::torch_rain_chance;
    assert!(torch_rain_chance(BLOCK_TORCH_LIT, false) > 0.0, "a shower did not threaten a grass wad");
    assert_eq!(torch_rain_chance(BLOCK_TORCH_LIT | TARRED, false), 0.0, "a shower put out a tarred torch");
    assert!(torch_rain_chance(BLOCK_TORCH_LIT | TARRED, true) > 0.0, "nothing ever puts a tarred torch out");
    assert!(torch_rain_chance(BLOCK_TORCH_LIT | TARRED, true) < torch_rain_chance(BLOCK_TORCH_LIT, true));
    // ...and the grass one is the dimmer light.
    assert!(crate::types::carried_light(BLOCK_TORCH_LIT) < crate::types::carried_light(BLOCK_TORCH_LIT | TARRED));
    assert!(!crate::wet::gets_wet(BLOCK_TORCH | TARRED), "tallow soaked up the rain");
    assert!(crate::wet::gets_wet(BLOCK_TORCH));
}

#[test]
fn a_torch_that_goes_out_leaves_the_stick_rather_than_nothing() {
    // The difference from `wear_tool`, and it is the whole reason
    // `burn_torch` is its own function: an axe that wears through is
    // gone, and a torch that burns out is a stick a player still has
    // and can re-wad. A slot cleared here would be a stick quietly
    // eaten by the dark.
    use crate::types::{BLOCK_TORCH_LIT, BLOCK_TORCH_SPENT, TORCH_LIFE};
    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH_LIT, 1);
    assert_eq!(pack.burn_torch(0, TORCH_LIFE), TorchBurn::WentOut);
    assert_eq!(pack.block_in(0), Some(BLOCK_TORCH_SPENT));
    assert_eq!(pack.count_in(0), 1);
    // And the wear went with the fibre: the next wad is a full one.
    assert_eq!(
        pack.slots[0].as_ref().map(|s| s.damage),
        Some(0),
        "a spent torch remembers a burn it no longer has"
    );
}

#[test]
fn lighting_a_pile_of_torches_lights_exactly_one_of_them() {
    // A lit torch is `ONE` in the block table, so a stack of them
    // cannot exist -- and a gesture that lit the whole pile would be
    // a player striking eight torches at once. One leaves the pile,
    // the rest stay where they were.
    use crate::types::{BLOCK_TORCH, BLOCK_TORCH_LIT};
    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH, 5);
    assert!(pack.light_torch(0, BLOCK_TORCH_LIT));
    assert_eq!(pack.count(BLOCK_TORCH), 4);
    assert_eq!(pack.count(BLOCK_TORCH_LIT), 1);
}

#[test]
fn a_torch_is_not_lit_when_there_is_nowhere_to_put_it() {
    // The refusal is deliberate and it is the safe way round. With
    // the pack full, the choice is between lighting the whole pile
    // and dropping a torch on the floor; doing nothing at all is
    // the only one of the three that cannot lose anything.
    use crate::types::{BLOCK_STONE, BLOCK_TORCH, BLOCK_TORCH_LIT};
    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH, 5);
    for slot in 1..pack.slots.len() {
        pack.slots[slot] = Some(Stack { block: BLOCK_STONE, count: 1, damage: 0 });
    }
    assert!(!pack.light_torch(0, BLOCK_TORCH_LIT));
    assert_eq!(pack.count(BLOCK_TORCH), 5, "a torch was lost lighting one");
    assert_eq!(pack.count(BLOCK_TORCH_LIT), 0);
}

#[test]
fn nothing_but_a_torch_burns_and_nothing_but_a_ready_one_lights() {
    // Both gestures are asked of every slot the player selects, so
    // both have to be silent about everything else in the game.
    use crate::types::{BLOCK_STONE_AXE, BLOCK_STONE, BLOCK_TORCH_LIT, BLOCK_TORCH_SPENT};
    for block in [BLOCK_STONE, BLOCK_STONE_AXE, BLOCK_TORCH_SPENT] {
        let mut pack = Inventory::new();
        pack.add(block, 1);
        assert_eq!(
            pack.burn_torch(0, 100),
            TorchBurn::NoTorch,
            "{} burned down",
            crate::types::block_name(block)
        );
        assert!(
            !pack.light_torch(0, BLOCK_TORCH_LIT),
            "{} caught fire",
            crate::types::block_name(block)
        );
        assert_eq!(pack.block_in(0), Some(block));
    }
}

#[test]
fn a_fresh_tool_is_whole_and_wear_is_a_fraction_of_it() {
    use crate::types::BLOCK_IRON_PICKAXE;
    let fresh = Stack::new(BLOCK_IRON_PICKAXE, 1);
    assert_eq!(fresh.condition(), 1.0);
    assert!(!fresh.is_broken());
    let total = crate::types::tool_durability(BLOCK_IRON_PICKAXE).unwrap();
    let half = Stack::worn(BLOCK_IRON_PICKAXE, 1, total / 2);
    assert!((half.condition() - 0.5).abs() < 0.02, "{}", half.condition());
    assert!(Stack::worn(BLOCK_IRON_PICKAXE, 1, total).is_broken());
    // A block that is not a tool is always whole, whatever number it
    // is carrying: nothing reads wear off one.
    assert_eq!(Stack::worn(crate::types::BLOCK_STONE, 1, 99).condition(), 1.0);
}

#[test]
fn wear_off_a_wire_is_clamped_rather_than_believed() {
    use crate::types::{tool_durability, BLOCK_STONE_AXE, BLOCK_STONE};
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::worn(BLOCK_STONE_AXE, 1, 9_999));
    inventory.slots[1] = Some(Stack::worn(BLOCK_STONE, 4, 7));
    inventory.sanitize();
    assert_eq!(
        inventory.slots()[0].unwrap().damage,
        tool_durability(BLOCK_STONE_AXE).unwrap()
    );
    assert_eq!(inventory.slots()[1].unwrap().damage, 0, "a rock was worn out");
}

#[test]
fn a_stacked_tool_out_of_an_old_save_is_repaired() {
    // Saves written before tools stopped stacking have slots with
    // eight axes in them. `sanitize` is where everything off a disk
    // or a socket is brought back inside the rules -- and it has to
    // clamp to the *block's* limit, or the old slot survives every
    // load for ever.
    use crate::types::BLOCK_STONE_AXE;
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE_AXE, 8));
    inventory.sanitize();
    assert_eq!(inventory.count_in(0), 1);
}

#[test]
fn a_malformed_inventory_from_the_wire_is_repaired() {
    // Slot counts and stack limits change between versions, so the
    // shape of what arrives is not ours to assume.
    let mut inventory = Inventory {
        slots: vec![
            Some(Stack::new(BLOCK_STONE, MAX_STACK * 9)),
            Some(Stack::new(BLOCK_DIRT, 0)),
        ],
    };
    inventory.sanitize();
    assert_eq!(inventory.slots().len(), SLOTS);
    assert_eq!(inventory.count_in(0), MAX_STACK, "an oversized stack survived");
    assert_eq!(inventory.block_in(1), None, "an empty stack kept its slot");
}

#[test]
fn taking_from_a_slot_that_is_not_there_is_not_a_panic() {
    let mut inventory = Inventory::new();
    assert_eq!(inventory.take_from(9_999, 1), 0);
    assert_eq!(inventory.take_from(0, 1), 0);
}

#[test]
fn rejected_and_partial_transfers_preserve_legacy_stack_counts() {
    let mut pack = Inventory::new();
    let mut chest = Inventory::chest();
    pack.slots[0] = Some(Stack::new(BLOCK_STONE, MAX_STACK + 5));
    chest.slots.fill(Some(Stack::new(BLOCK_DIRT, MAX_STACK)));
    assert!(!move_between(&mut pack, 0, &mut chest, 0));
    assert!(!quick_move_between(&mut pack, 0, &mut chest));
    assert_eq!(pack.count_in(0), MAX_STACK + 5);
    chest.slots[0] = Some(Stack::new(BLOCK_STONE, MAX_STACK - 1));
    assert!(split_some_between(&mut pack, 0, &mut chest, 0, 7));
    assert_eq!(pack.count_in(0), MAX_STACK + 4);
    assert_eq!(chest.count_in(0), MAX_STACK);
}

#[test]
fn an_overfull_stack_has_no_room_rather_than_panicking() {
    // Stacks over the limit are not supposed to exist, and arrive
    // anyway: `sanitize` exists because inventories come off sockets
    // and out of saves written when `MAX_STACK` was a different
    // number. Asking such a slot how much room it has subtracted the
    // larger from the smaller -- a panic in a debug build, and an
    // answer of about four billion in a release one, which reads as
    // "yes, plenty of room" and hands the caller a slot that cannot
    // take anything.
    let mut inventory = Inventory::new();
    inventory.slots[0] = Some(Stack::new(BLOCK_STONE, MAX_STACK + 5));
    for slot in inventory.slots.iter_mut().skip(1) {
        *slot = Some(Stack::new(BLOCK_DIRT, MAX_STACK));
    }
    assert!(!inventory.has_room_for(BLOCK_STONE, 1));

    // ...and it is still counted honestly everywhere else, so
    // `sanitize` has something to find.
    assert_eq!(inventory.count(BLOCK_STONE), MAX_STACK + 5);
    inventory.sanitize();
    assert_eq!(inventory.count(BLOCK_STONE), MAX_STACK);
}

/// **A barter stall carried in a pack or left in a chest comes back a
/// chest**, the same number of them, when the inventory is read off a disk
/// (`types::retired_as`).
#[test]
fn a_stall_in_an_old_pack_or_chest_is_read_back_as_a_chest() {
    let mut chest = Inventory::chest();
    chest.put_in_slot(3, Stack::new(crate::types::RETIRED_STALL, 2));
    chest.put_in_slot(4, Stack::new(crate::types::BLOCK_FLINT, 5));
    chest.sanitize();
    assert_eq!(chest.block_in(3), Some(crate::types::BLOCK_CHEST), "a stall stayed a stall");
    assert_eq!(chest.count_in(3), 2, "the stalls were not counted over as chests");
    assert_eq!(chest.count_in(4), 5, "the flint beside the stall changed");
}

#[test]
fn a_grass_torch_doused_is_the_bare_stick_and_a_tarred_one_is_itself_unlit_with_what_it_had_burnt() {
    // The decision a flooded cave is: fibre drowns, tallow sheds the water.
    use crate::types::{is_tarred_torch, BLOCK_TORCH, BLOCK_TORCH_LIT, BLOCK_TORCH_SPENT, TARRED};
    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH_LIT, 1);
    pack.burn_torch(0, 3_000);
    assert_eq!(pack.douse_torch(0), Some(BLOCK_TORCH_SPENT));
    assert_eq!(pack.slots[0].as_ref().map(|s| (s.block, s.damage)), Some((BLOCK_TORCH_SPENT, 0)), "the stick remembers a wad it lost");

    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH_LIT | TARRED, 1);
    pack.burn_torch(0, 3_000);
    let out = pack.douse_torch(0).expect("a lit tarred torch was not there to put out");
    assert_eq!(out, BLOCK_TORCH | TARRED, "the water left {out:#x}, not the tarred torch unlit");
    assert!(is_tarred_torch(out));
    assert_eq!(pack.slots[0].as_ref().map(|s| s.damage), Some(3_000), "the dip gave back the wad it had burnt");
    // ...and keeps it over the wire and a save, which both sanitize.
    pack.sanitize();
    assert_eq!(pack.slots[0].as_ref().map(|s| s.damage), Some(3_000), "a snapshot or a save gave the wad back");
    // Nothing lit, nothing to douse.
    assert_eq!(pack.douse_torch(0), None, "an unlit torch was put out twice");
}

#[test]
fn a_tarred_torch_put_out_in_water_and_lit_again_burns_for_what_it_had_left() {
    // A dip in a pool is not the way to a fresh wad: lit again at a fire it
    // goes on from where the water stopped it.
    use crate::types::{BLOCK_TORCH_LIT, TARRED, TARRED_TORCH_LIFE};
    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH_LIT | TARRED, 1);
    pack.burn_torch(0, TARRED_TORCH_LIFE - 100);
    pack.douse_torch(0);
    assert!(pack.light_torch(0, BLOCK_TORCH_LIT), "the doused tarred torch would not take a flame");
    assert_eq!(pack.burn_torch(0, 50), TorchBurn::Burning);
    assert_eq!(pack.burn_torch(0, 50), TorchBurn::WentOut, "the relit torch burnt a second whole wad");
}

#[test]
fn a_fresh_torch_lights_with_a_whole_wad_whatever_its_maker_wrote_on_it() {
    // `light_torch` keeps the wear now, and the wear only: the maker's byte
    // over it is not burnt fibre.
    use crate::types::{BLOCK_TORCH, BLOCK_TORCH_LIT};
    let mut pack = Inventory::new();
    pack.slots[0] = Some(Stack { block: BLOCK_TORCH, count: 1, damage: 0xFF << crate::quality::QUALITY_SHIFT });
    assert!(pack.light_torch(0, BLOCK_TORCH_LIT));
    assert_eq!(pack.slots[0].as_ref().map(|s| s.wear()), Some(0), "a new torch lit already part burnt");
}
