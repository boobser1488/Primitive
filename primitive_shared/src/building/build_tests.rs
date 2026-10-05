use super::*;
use crate::types::{
    BLOCK_CHALK_GRAVEL, BLOCK_COBBLESTONE, BLOCK_GRANITE_COBBLE, BLOCK_GRANITE_PEBBLE, BLOCK_GRASS,
    BLOCK_GRAVEL, BLOCK_LOAM, BLOCK_SAND, BLOCK_STONE,
};

fn dig_out(block: BlockId) -> Vec<BlockId> {
    // One swing at a time, the way the server takes them: a handful per
    // slice while there is a bite to take, and the rest at the break.
    let mut got = Vec::new();
    let mut cell = block;
    loop {
        match crate::dig::next_bite(cell, crate::dig::Side::PosY) {
            Some(next) => {
                got.extend(slice_handful(cell));
                cell = next;
            }
            None => {
                let (handful, n) = handfuls_left(cell).expect("the last quarter is a handful");
                got.extend(std::iter::repeat_n(handful, n as usize));
                return got;
            }
        }
    }
}

#[test]
fn a_block_of_loose_ground_digs_out_into_four_handfuls_of_itself() {
    for block in [BLOCK_DIRT, BLOCK_LOAM, BLOCK_SAND, BLOCK_GRAVEL, BLOCK_CHALK_GRAVEL, BLOCK_CLAY, BLOCK_GRANITE_COBBLE] {
        let got = dig_out(block);
        assert_eq!(got.len(), 4, "{block} gave {got:?}");
        assert!(got.iter().all(|&h| h == got[0]), "four different handfuls out of {block}");
        assert_eq!(block_of_handful(got[0]), Some(block), "a handful of {block} heaps into something else");
    }
    // Stone breaks into cobble, and a quarter of a cobble is chips.
    assert_eq!(dig_out(BLOCK_STONE)[0], handful_of(BLOCK_COBBLESTONE).unwrap());
}

#[test]
fn four_handfuls_heaped_in_place_are_the_block_again_rock_and_all() {
    let handful = handful_of(BLOCK_CHALK_GRAVEL).unwrap();
    let mut cell = BLOCK_AIR;
    for quarter in 1..=4 {
        let laid = lay(cell, handful, false, BLOCK_STONE, false).expect("a handful goes down");
        assert_eq!(laid.spends, 1);
        cell = laid.result;
        if quarter < 4 {
            let (_, max) = stage_box(cell).or(crate::dig::bite_box(cell)).unwrap();
            assert!((max[1] - quarter as f32 / 4.0).abs() < 1e-6, "{quarter} handfuls are {} high", max[1]);
        }
    }
    assert_eq!(cell, BLOCK_CHALK_GRAVEL);
    // ...and a handful of something else does not go on the heap.
    let heap_of_chalk = crate::dig::heaped(BLOCK_CHALK_GRAVEL);
    assert!(!builds_on(heap_of_chalk, handful_of(BLOCK_SAND).unwrap()));
}

#[test]
fn a_handful_is_not_heaped_on_air_or_on_a_heap_part_way_up() {
    let handful = handful_of(BLOCK_SAND).unwrap();
    assert!(lay(BLOCK_AIR, handful, false, BLOCK_AIR, false).is_err());
    assert!(lay(BLOCK_AIR, handful, false, crate::dig::heaped(BLOCK_SAND), false).is_err());
}

#[test]
fn a_handful_weighs_a_quarter_of_the_block_it_came_out_of() {
    for block in [BLOCK_DIRT, BLOCK_SAND, BLOCK_GRANITE_COBBLE, BLOCK_CLAY] {
        let handful = handful_of(block).unwrap();
        let (whole, quarter) = (crate::types::block_weight(block), crate::types::block_weight(handful));
        assert!((quarter * 4.0 - whole).abs() < 1e-4, "{block}: {quarter} x4 is not {whole}");
    }
}

#[test]
fn every_handful_id_names_its_block_and_nothing_else_is_a_handful() {
    for &handful in &HANDFULS {
        for (n, &block) in sources(handful).iter().enumerate() {
            let id = numbered(handful, n);
            assert!(crate::types::is_known_block(id), "handful {id:#06x} of {block} is refused");
            if handful_of(block) == Some(id) {
                assert_eq!(block_of_handful(id), Some(block));
            }
        }
        let past = sources(handful).len();
        if past < 16 {
            assert!(!crate::types::is_known_block(numbered(handful, past)), "a handful past the table is accepted");
        }
    }
}

#[test]
fn a_mortared_wall_is_four_courses_of_a_brick_and_a_trowel_and_ends_as_brickwork() {
    let mut cell = BLOCK_AIR;
    for course in 1..=4u32 {
        let laid = lay(cell, BLOCK_BRICK, true, BLOCK_STONE, false).expect("a course goes on");
        assert!(laid.mortar, "course {course} took no mortar");
        cell = laid.result;
        assert!(crate::types::is_known_block(cell));
    }
    assert_eq!(cell, BLOCK_BRICKS);
    // ...and without a trowel the second course is refused, not laid dry.
    let one = lay(BLOCK_AIR, BLOCK_BRICK, true, BLOCK_STONE, false).unwrap().result;
    assert!(lay(one, BLOCK_BRICK, false, BLOCK_STONE, false).is_err());
}

#[test]
fn bricks_laid_dry_come_down_in_a_third_of_the_time_and_give_every_brick_back() {
    let mut cell = BLOCK_AIR;
    for _ in 0..4 {
        cell = lay(cell, BLOCK_BRICK, false, BLOCK_STONE, false).unwrap().result;
    }
    assert_eq!(block_kind(cell), BLOCK_DRY_BRICKS);
    assert_eq!(stage_box(cell), None, "a dry wall four courses up fills its cell");
    let dry = crate::types::break_seconds(cell).unwrap();
    let mortared = crate::types::break_seconds(BLOCK_BRICKS).unwrap();
    assert!(dry * 3.0 <= mortared + 1e-3, "dry {dry}s against mortared {mortared}s");
    assert_eq!(refund(cell), Some(vec![(BLOCK_BRICK, 4)]));
}

#[test]
fn a_dry_stone_wall_starts_on_a_footing_stone_and_only_the_finished_one_bars_a_flock() {
    assert!(!builds_on(BLOCK_AIR, BLOCK_PEBBLE), "a wall begun on nothing");
    let mut cell = BLOCK_GRANITE_PEBBLE;
    let mut spent = 1;
    for _ in 0..4 {
        assert!(!bars_animals(cell));
        let laid = lay(cell, BLOCK_PEBBLE, false, BLOCK_STONE, false).unwrap();
        spent += laid.spends;
        cell = laid.result;
    }
    assert!(bars_animals(cell));
    assert_eq!(spent, 8, "a cell of dry stone is eight stones, the footing one among them");
    assert_eq!(refund(cell), Some(vec![(BLOCK_PEBBLE, 8)]));
}

#[test]
fn wattle_is_a_stake_woven_then_daubed_and_the_rain_takes_wet_daub_off_it() {
    let woven = lay(BLOCK_STAKE, BLOCK_STICK, false, BLOCK_STONE, true).unwrap().result;
    assert!(!closes(woven), "bare rods closed a room");
    let (min, max) = stage_box(woven).unwrap();
    assert!(max[2] - min[2] < 0.2 && max[0] - min[0] == 1.0, "a panel along x is thin across z");
    let daubed = lay(woven, BLOCK_DAUB, false, BLOCK_STONE, true).unwrap().result;
    assert!(is_wet(daubed) && closes(daubed));
    assert_eq!(washed(daubed), woven);
    assert!(!is_wet(dried(daubed)));
    assert_eq!(washed(dried(daubed)), dried(daubed), "rain undid dry daub");
}

#[test]
fn a_cob_lift_waits_for_the_one_under_it_to_dry() {
    let one = lay(BLOCK_AIR, BLOCK_COB, false, BLOCK_STONE, false).unwrap().result;
    assert!(is_wet(one));
    assert!(lay(one, BLOCK_COB, false, BLOCK_STONE, false).is_err(), "cob went onto a wet lift");
    let two = lay(dried(one), BLOCK_COB, false, BLOCK_STONE, false).unwrap().result;
    assert_eq!(courses(two), 2);
    assert_eq!(washed(two), dried(one), "rain took more than the wet lift");
    assert_eq!(washed(one), BLOCK_AIR);
}

#[test]
fn a_wall_part_way_up_is_collided_and_drawn_as_the_courses_laid() {
    let two = lay(dried(lay(BLOCK_AIR, BLOCK_COB, false, BLOCK_STONE, false).unwrap().result), BLOCK_COB, false, BLOCK_STONE, false)
        .unwrap()
        .result;
    let two = dried(two);
    let mut boxes = Vec::new();
    crate::geometry::for_each_block_box(two, 0, 0, 0, |_, _, _| BLOCK_AIR, |a, b| boxes.push((a, b)));
    assert_eq!(boxes, vec![([0.0; 3], [1.0, 0.5, 1.0])]);
    assert!((crate::types::collision_height(two) - 0.5).abs() < 1e-6);
    assert!(!crate::types::is_opaque(two) && !crate::types::has_full_top(two));
    assert!(!crate::types::blocks_the_sky(two), "half a wall closed a room");
}

#[test]
fn every_stage_of_every_wall_is_an_id_the_game_accepts_and_nothing_past_it_is() {
    for kind in [BLOCK_BRICK_COURSES, BLOCK_DRY_BRICKS, BLOCK_DRY_STONE_WALL, BLOCK_WATTLE, BLOCK_COB_WALL] {
        for n in 1..=4u8 {
            for flag in [0, STAGE_FLAG] {
                let id = with_courses(kind, n, flag);
                assert_eq!(crate::types::is_known_block(id), is_valid(id), "{id:#06x}");
            }
        }
    }
    assert!(!is_valid(with_courses(BLOCK_BRICK_COURSES, 4, 0)), "a mortared wall of four is brickwork");
    assert!(!is_valid(with_courses(BLOCK_DRY_BRICKS, 2, STAGE_FLAG)));
    assert!(!is_valid(with_courses(BLOCK_WATTLE, 4, 0)));
}

#[test]
fn nothing_new_is_built_over_a_grass_block_or_under_a_heap() {
    // A handful on turf goes into the cell over it, not into the turf.
    assert!(!builds_on(BLOCK_GRASS, handful_of(BLOCK_DIRT).unwrap()));
    assert!(builds_on(BLOCK_TALL_GRASS, BLOCK_COB), "a tuft stopped a wall");
}

#[test]
fn the_ids_still_free_under_seven_hundred_are_listed() {
    // Not a check: a list, for the next change that adds blocks. It
    // prints what `blocks::BLOCKS` has not taken, so nobody counts
    // through a run by hand and lands on an id a save already holds.
    let free: Vec<BlockId> = (1..700).filter(|&id| !crate::blocks::is_defined(id)).collect();
    println!("{} ids free under 700: {free:?}", free.len());
    for id in [BLOCK_HANDFUL_EARTH, BLOCK_COB_WALL] {
        assert!(crate::blocks::is_defined(id));
    }
}
