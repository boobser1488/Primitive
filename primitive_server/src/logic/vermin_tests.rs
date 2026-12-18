use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_DRIED_MEAT, BLOCK_HIDE};

fn chest_with(at: ChestPos, stack: Stack) -> Chests {
    let mut chests = Chests::new();
    chests.edit(at, |contents| {
        contents.put_in_slot(0, stack);
    });
    chests
}

#[test]
fn rats_come_at_night_where_a_player_has_been_living() {
    let mut vermin = Vermin::new();
    // Ten minutes in one room, which is an evening's building.
    for _ in 0..600 {
        vermin.tick(&[(4.0, 4.0)], 1.0);
    }
    let dark_floor = |cell: (i32, i32)| dark_floor_in(cell, true, |_, _| Some((64.0, 0)));
    assert!(
        vermin.somewhere_to_come_out(true, dark_floor).is_some(),
        "nothing came to a dark house at night"
    );
    // ...and not by day, whatever the map says.
    assert!(vermin.somewhere_to_come_out(false, dark_floor).is_none());
}

#[test]
fn nothing_comes_out_in_a_wilderness_a_player_has_only_walked_through() {
    let mut vermin = Vermin::new();
    // An hour's walk: a second in each of a hundred cells, twice over.
    for _ in 0..2 {
        for step in 0..100 {
            vermin.tick(&[((step * haunt::CELL) as f32, 0.0)], 1.0);
        }
    }
    let anywhere = |cell: (i32, i32)| {
        let (x, z) = haunt::cell_centre(cell);
        Some((x, 64.0, z))
    };
    assert!(
        vermin.somewhere_to_come_out(true, anywhere).is_none(),
        "a walk through a wood summoned rats to it"
    );
}

#[test]
fn a_lamp_in_the_storeroom_is_the_whole_of_the_defence() {
    let mut vermin = Vermin::new();
    for _ in 0..600 {
        vermin.tick(&[(4.0, 4.0)], 1.0);
    }
    let lit = |cell: (i32, i32)| {
        dark_floor_in(cell, true, |_, _| Some((64.0, vermin::LIGHT_KEEPS_THEM_OUT)))
    };
    assert!(
        vermin.somewhere_to_come_out(true, lit).is_none(),
        "a lit room is still a nest"
    );
}

#[test]
fn a_rat_spoils_what_is_on_a_rack_beside_it() {
    // A rack is a container (`primitive_shared::rack`), so this is the
    // same pass that robs a chest -- which is the whole reason the
    // raid is written against containers and not against chests.
    let at = (10, 64, 10);
    let mut chests = chest_with(at, Stack::new(BLOCK_HIDE, 2));
    let rat = (10.5, 64.5, 11.0);
    let changed = raid(&mut chests, &[rat], |_| 0);
    assert_eq!(changed, vec![at], "the rack was left alone");
    let left = chests.contents(at).slots()[0].expect("the rack was stripped");
    assert_eq!(left.count, 1, "the rat took {} skins", 2 - left.count);
}

#[test]
fn a_rat_on_the_other_side_of_the_house_takes_nothing() {
    let at = (10, 64, 10);
    let mut chests = chest_with(at, Stack::new(BLOCK_DRIED_MEAT, 8));
    let far = (10.5, 64.5, 10.5 + REACH + 1.0);
    assert!(raid(&mut chests, &[far], |_| 0).is_empty());
    assert_eq!(chests.contents(at).slots()[0].unwrap().count, 8);
}

#[test]
fn a_lit_chest_is_not_robbed_however_full_it_is() {
    let at = (10, 64, 10);
    let mut chests = chest_with(at, Stack::new(BLOCK_DRIED_MEAT, 8));
    let rat = (10.5, 64.5, 11.0);
    assert!(raid(&mut chests, &[rat], |_| vermin::LIGHT_KEEPS_THEM_OUT).is_empty());
    assert_eq!(chests.contents(at).slots()[0].unwrap().block, BLOCK_DRIED_MEAT);
}

#[test]
fn a_sprig_of_wormwood_turns_a_rat_away_and_is_spent_doing_it() {
    use primitive_shared::types::BLOCK_WORMWOOD;
    let at = (10, 64, 10);
    let mut chests = chest_with(at, Stack::new(BLOCK_DRIED_MEAT, 8));
    chests.edit(at, |contents| {
        contents.put_in_slot(1, Stack::new(BLOCK_WORMWOOD, 2));
    });
    let rat = (10.5, 64.5, 11.0);
    // Two nights, two sprigs: the meat is untouched and the wormwood gone.
    for night in 0..2 {
        assert_eq!(raid(&mut chests, &[rat], |_| 0), vec![at], "night {night}: the rat did not come to the box");
        assert_eq!(chests.contents(at).slots()[0].unwrap(), Stack::new(BLOCK_DRIED_MEAT, 8), "night {night}");
    }
    assert!(chests.contents(at).slots()[1].is_none(), "the wormwood was never spent");
    // The third night there is nothing bitter left in the box.
    raid(&mut chests, &[rat], |_| 0);
    assert_ne!(chests.contents(at).slots()[0].unwrap(), Stack::new(BLOCK_DRIED_MEAT, 8), "the meat kept with no wormwood");
}

#[test]
fn a_box_of_rubble_is_not_worth_the_trip() {
    let at = (10, 64, 10);
    let mut chests = chest_with(at, Stack::new(BLOCK_COBBLESTONE, 40));
    let rat = (10.5, 64.5, 11.0);
    assert!(raid(&mut chests, &[rat], |_| 0).is_empty());
}

#[test]
fn one_rat_takes_one_thing_however_many_chests_are_in_reach() {
    let mut chests = Chests::new();
    for z in 9..=11 {
        chests.edit((10, 64, z), |contents| {
            contents.put_in_slot(0, Stack::new(BLOCK_DRIED_MEAT, 8));
        });
    }
    let changed = raid(&mut chests, &[(10.5, 64.5, 10.5)], |_| 0);
    assert_eq!(changed.len(), 1, "one rat robbed {} chests", changed.len());
}

#[test]
fn the_store_comes_apart_a_rung_a_night_rather_than_all_at_once() {
    use primitive_shared::types::BLOCK_SALTED_MEAT;
    let at = (0, 64, 0);
    let mut chests = chest_with(at, Stack::new(BLOCK_DRIED_MEAT, 6));
    let rat = (0.5, 64.5, 1.0);
    raid(&mut chests, &[rat], |_| 0);
    let after = chests.contents(at).slots()[0].expect("the store went in one pass");
    assert_ne!(after.block, BLOCK_SALTED_MEAT, "the ladder went the wrong way");
    assert_eq!(after.count, 5, "the rat ate more than one");
    assert!(
        primitive_shared::vermin::spoiled(BLOCK_DRIED_MEAT).is_some(),
        "dried meat has no rung below it"
    );
}

#[test]
fn the_house_is_only_ever_so_infested() {
    assert_eq!(Vermin::room_for_more(0), vermin::MOST_RATS);
    assert_eq!(Vermin::room_for_more(vermin::MOST_RATS), 0);
    assert_eq!(Vermin::room_for_more(vermin::MOST_RATS + 5), 0);
}

#[test]
fn a_rat_comes_out_against_a_wall_and_not_in_the_middle_of_the_floor() {
    // Every column in the cell is a dark floor, so what decides is the
    // order -- and the order has to start at the cell's edge.
    let at = dark_floor_in((0, 0), true, |_, _| Some((64.0, 0))).expect("nowhere to stand");
    let edge = at.0.floor() as i32 == 0
        || at.2.floor() as i32 == 0
        || at.0.floor() as i32 == haunt::CELL - 1
        || at.2.floor() as i32 == haunt::CELL - 1;
    assert!(edge, "a rat came out at {at:?}, in the middle of the room");
}

fn scratch_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("primitive-haunts-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn the_house_is_still_lived_in_after_the_server_restarts() {
    let dir = scratch_dir("roundtrip");
    let mut vermin = Vermin::new();
    for _ in 0..240 {
        vermin.tick(&[(3.0, 3.0), (100.0, -40.0)], 1.0);
    }
    assert!(vermin.haunts().is_lived_in(3.0, 3.0));
    let saved = vermin.save(&dir).expect("saved");
    assert_eq!(saved, vermin.haunts().len());
    let mut again = Vermin::new();
    assert_eq!(again.load(&dir).expect("loaded"), saved);
    assert_eq!(again.haunts().cells(), vermin.haunts().cells(), "the map came back different");
    assert!(again.haunts().is_lived_in(3.0, 3.0), "a restart forgot where the player lives");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_world_saved_before_the_map_was_loads_as_nobody_living_anywhere() {
    let dir = scratch_dir("old");
    std::fs::create_dir_all(&dir).expect("dir");
    let mut vermin = Vermin::new();
    assert_eq!(vermin.load(&dir).expect("an old save refused to load"), 0);
    assert!(vermin.haunts().is_empty());
    // ...and a file from some other version of the format is the same
    // empty map, not garbage and not a refusal to start.
    std::fs::write(dir.join("haunts.bin"), [9u8, 0, 0, 0, 1, 2, 3]).expect("written");
    assert_eq!(vermin.load(&dir).expect("a strange file refused to load"), 0);
    assert!(vermin.haunts().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_map_of_habits_is_not_a_map_of_one_long_frame() {
    // A server that hung for an hour must not come back to a mansion:
    // one tick is worth at most one second of living somewhere.
    let mut vermin = Vermin::new();
    vermin.tick(&[(0.0, 0.0)], 3600.0);
    assert!(
        !vermin.haunts().is_lived_in(0.0, 0.0),
        "one frame built a home"
    );
}
