use super::*;
use primitive_shared::types::{BLOCK_DIRT, BLOCK_STONE};

const AT: ChestPos = (12, 34, -56);

#[test]
fn an_untouched_chest_is_empty_and_costs_nothing() {
    let chests = Chests::new();
    assert!(chests.contents(AT).is_empty());
    assert_eq!(chests.len(), 0, "asking about a chest created one");
}

#[test]
fn what_goes_in_comes_back_out() {
    let mut chests = Chests::new();
    chests.edit(AT, |inventory| inventory.add(BLOCK_STONE, 40));
    assert_eq!(chests.contents(AT).count(BLOCK_STONE), 40);
    assert_eq!(chests.len(), 1);
}

#[test]
fn emptying_a_chest_forgets_it() {
    // Or a world's save grows with how much has been *built* rather
    // than with what is in it.
    let mut chests = Chests::new();
    chests.edit(AT, |inventory| inventory.add(BLOCK_STONE, 5));
    assert_eq!(chests.len(), 1);
    chests.edit(AT, |inventory| inventory.take_exact(BLOCK_STONE, 5));
    assert_eq!(chests.len(), 0, "an emptied chest kept its entry");
}

#[test]
fn breaking_one_hands_back_everything_in_it() {
    let mut chests = Chests::new();
    chests.edit(AT, |inventory| {
        inventory.add(BLOCK_STONE, 9);
        inventory.add(BLOCK_DIRT, 3);
    });
    let spilled = chests.take(AT).expect("nothing came back");
    assert_eq!(spilled.count(BLOCK_STONE), 9);
    assert_eq!(spilled.count(BLOCK_DIRT), 3);
    assert_eq!(chests.len(), 0);
    assert!(chests.take(AT).is_none(), "it came back twice");
}

#[test]
fn a_chest_that_saved_a_filled_jug_loads_one_back() {
    use primitive_shared::inventory::{filled_jug, jug_contents};
    use primitive_shared::types::BLOCK_GRAIN;
    // **The format did not have to change for this, and the test is
    // here to say so.** What is in a jug rides in
    // `inventory::Stack::damage` (see `inventory::jug_contents`),
    // which is precisely what `SAVE_FORMAT_VERSION` 2 was bumped
    // for -- so a chest file already carries it and a v2 file
    // written before jugs held anything reads back as jugs holding
    // nothing, which is what it is. Had the contents needed a
    // fourth field on `Stack`, this file would be v3 and every v2
    // chest in the world would decode into nonsense.
    assert_eq!(SAVE_FORMAT_VERSION, 2, "the chest format moved under a jug");

    let dir = std::env::temp_dir().join(format!(
        "primitive_chests_{}_{}",
        std::process::id(),
        "jug"
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let mut chests = Chests::new();
    chests.edit(AT, |inventory| {
        inventory.put_in_slot(0, filled_jug(BLOCK_GRAIN, 12));
    });
    assert_eq!(chests.save(&dir).expect("save"), 1);

    let mut read_back = Chests::new();
    assert_eq!(read_back.load(&dir).expect("load"), 1);
    assert_eq!(
        jug_contents(&read_back.contents(AT).slots()[0].unwrap()),
        Some((BLOCK_GRAIN, 12)),
        "the grain did not survive the disk"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chests_survive_a_round_trip_through_a_file() {
    let dir = std::env::temp_dir().join(format!(
        "primitive_chests_{}_{}",
        std::process::id(),
        "roundtrip"
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let mut chests = Chests::new();
    chests.edit(AT, |inventory| inventory.add(BLOCK_STONE, 77));
    chests.edit((0, 0, 0), |inventory| inventory.add(BLOCK_DIRT, 1));
    assert!(chests.is_dirty());
    assert_eq!(chests.save(&dir).expect("save"), 2);
    assert!(!chests.is_dirty(), "saving left it looking unsaved");

    let mut read_back = Chests::new();
    assert_eq!(read_back.load(&dir).expect("load"), 2);
    assert_eq!(read_back.contents(AT).count(BLOCK_STONE), 77);
    assert_eq!(read_back.contents((0, 0, 0)).count(BLOCK_DIRT), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

/// **The compartment is squares of the one container, so the format
/// did not change for it** -- and what could still lose it is a load
/// that clamps the length (`Inventory::sanitize`, which runs over every
/// entry here) or an empty-box default that is a chest's forty. A body
/// that went to disk with its rucksack must come back with it, on the
/// same square.
#[test]
fn a_saved_corpse_loads_with_its_rucksack_compartment() {
    use primitive_shared::inventory::{Stack, CORPSE_COMPARTMENT, CORPSE_SLOTS};
    let dir = std::env::temp_dir().join(format!("primitive_chests_{}_corpse", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let mut chests = Chests::new();
    chests.edit(AT, |inventory| {
        *inventory = Inventory::body(true);
        inventory.put_in_slot(CORPSE_COMPARTMENT.end - 1, Stack::new(BLOCK_STONE, 6));
    });
    chests.save(&dir).expect("save");

    let mut read_back = Chests::new();
    assert_eq!(read_back.load(&dir).expect("load"), 1);
    let body = read_back.contents(AT);
    assert_eq!(body.slots().len(), CORPSE_SLOTS, "the body came back without its rucksack");
    assert_eq!(body.block_in(CORPSE_COMPARTMENT.end - 1), Some(BLOCK_STONE));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_world_from_before_chests_existed_simply_has_none() {
    // The whole reason this is its own file rather than a field in
    // the world save: no migration, and nothing refused.
    let dir = std::env::temp_dir().join(format!("primitive_chests_{}_none", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");

    let mut chests = Chests::new();
    assert_eq!(chests.load(&dir).expect("a missing file is not an error"), 0);
    assert!(chests.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_this_build_cannot_read_is_refused_rather_than_ignored() {
    let dir = std::env::temp_dir().join(format!("primitive_chests_{}_bad", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(Chests::save_path(&dir), b"not a chest file").expect("write");

    let mut chests = Chests::new();
    assert!(
        chests.load(&dir).is_err(),
        "a corrupt file loaded as an empty world of chests"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
