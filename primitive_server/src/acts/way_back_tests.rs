use super::{bag_is_gone, remember_bag, stash_corpse, MAX_BAGS};
use crate::logic::containers::Chests;
use primitive_shared::inventory::Inventory;
use primitive_shared::types::{
    BLOCK_AIR, BLOCK_BACKPACK, BLOCK_CORPSE, BLOCK_DIRT, BLOCK_REMAINS, BLOCK_STICK,
    BLOCK_STONE, CHUNK_SIZE_Y,
};

fn floor_at_ten(_x: i32, y: i32, _z: i32) -> Option<primitive_shared::types::BlockId> {
    (0..CHUNK_SIZE_Y as i32)
        .contains(&y)
        .then_some(if y < 10 { BLOCK_STONE } else { BLOCK_AIR })
}

fn a_full_pack() -> Inventory {
    let mut carried = Inventory::new();
    assert_eq!(carried.add(BLOCK_DIRT, 23), 0);
    assert_eq!(carried.add(BLOCK_STICK, 5), 0);
    carried
}

#[test]
fn dying_leaves_one_body_holding_exactly_what_was_carried() {
    let mut chests = Chests::new();
    let carried = a_full_pack();
    let (at, leftovers) =
        stash_corpse(&mut chests, &carried, (3.5, 10.0, -2.5), floor_at_ten, |_, _, _| true)
            .expect("there was nowhere to put the body");
    assert!(leftovers.is_empty(), "something was turned away from an empty body");
    assert_eq!(chests.len(), 1, "one death left more than one body");
    let inside = chests.contents(at);
    assert_eq!(inside.count(BLOCK_DIRT), 23);
    assert_eq!(inside.count(BLOCK_STICK), 5);
    assert_eq!(inside.total_items(), carried.total_items());
}

#[test]
fn a_body_has_no_despawn_clock_and_outlasts_a_restart() {
    // A stack on the ground is gone after `items::LIFETIME`; a body
    // is a container, and the container store has no notion of time
    // at all -- the only way its contents leave is the rot, which
    // takes the soft half and nothing else (`carrion`), or a save
    // that loses them, which is what this checks.
    let dir = std::env::temp_dir().join(format!("primitive-body-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut chests = Chests::new();
    let carried = a_full_pack();
    let (at, _) =
        stash_corpse(&mut chests, &carried, (0.5, 10.0, 0.5), floor_at_ten, |_, _, _| true)
            .expect("a body");
    chests.save(&dir).expect("save");

    let mut after_a_restart = Chests::new();
    after_a_restart.load(&dir).expect("load");
    assert_eq!(
        after_a_restart.contents(at).total_items(),
        carried.total_items(),
        "the body came back from disk with less in it"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_map_forgets_the_oldest_body_and_never_the_newest() {
    let mut bags = Vec::new();
    for n in 0..(MAX_BAGS as i32 + 2) {
        remember_bag(&mut bags, (n * 100, 60, 0));
    }
    assert_eq!(bags.len(), MAX_BAGS);
    assert_eq!(
        bags.last(),
        Some(&((MAX_BAGS as i32 + 1) * 100, 60, 0)),
        "the newest body was dropped"
    );
    assert!(!bags.contains(&(0, 60, 0)), "the oldest body was kept");
}

#[test]
fn dying_twice_in_one_cell_is_one_mark_to_walk_to() {
    let mut bags = Vec::new();
    remember_bag(&mut bags, (5, 60, 5));
    remember_bag(&mut bags, (9, 60, 9));
    remember_bag(&mut bags, (5, 60, 5));
    assert_eq!(bags, vec![(9, 60, 9), (5, 60, 5)]);
}

#[test]
fn a_body_in_a_chunk_nobody_has_loaded_is_not_given_up_on() {
    // The far side of the world is exactly where a body lies.
    assert!(!bag_is_gone(None, false));
}

#[test]
fn an_emptied_or_broken_body_comes_off_the_map_and_a_full_one_stays() {
    assert!(!bag_is_gone(Some(BLOCK_CORPSE), true), "a body with things in it was given up on");
    assert!(bag_is_gone(Some(BLOCK_CORPSE), false), "an emptied body stayed on the map");
    assert!(bag_is_gone(Some(BLOCK_AIR), false), "a broken body stayed on the map");
    assert!(bag_is_gone(Some(BLOCK_STONE), true), "a buried body stayed on the map");
}

/// **The mark has to survive the body rotting.**
///
/// The corpse becomes bones where it lies, two days later
/// (`carrion::CORPSE_STEPS_TO_ROT`), and the cell does not move. A
/// check that only knew the fresh body would have taken the grave off
/// the map at the exact hour the player was hurrying to it -- and
/// they would have arrived at a cell their own map no longer drew.
#[test]
fn a_body_that_has_rotted_to_bones_is_still_on_the_map() {
    assert!(
        !bag_is_gone(Some(BLOCK_REMAINS), true),
        "the grave was forgotten the moment it rotted"
    );
    // ...and bones somebody has emptied are done with, like anything
    // else that has been emptied.
    assert!(bag_is_gone(Some(BLOCK_REMAINS), false));
}

/// **A world saved before bodies existed still has bags in it.**
///
/// Nothing makes a new backpack -- `leave_corpse` writes a corpse --
/// but the profile of everyone who died before the update lists cells
/// that hold one. Answering "gone" for those would have cleared every
/// old mark off every old map on the first tick after the update,
/// with the bags themselves still standing there, full and now
/// unfindable.
#[test]
fn a_backpack_left_by_an_older_build_is_still_worth_walking_to() {
    assert!(!bag_is_gone(Some(BLOCK_BACKPACK), true), "an old bag was given up on");
    assert!(bag_is_gone(Some(BLOCK_BACKPACK), false), "an emptied old bag stayed on the map");
}
