use super::*;
use crate::dig::{self, snow_layer};
use crate::types::{
    BLOCK_GRASS, BLOCK_SNOW_COVER, BLOCK_STONE, BLOCK_STOOL, BLOCK_TABLE, BLOCK_TALL_GRASS, BLOCK_THATCH_SLAB,
};
use std::collections::HashMap;

/// A field of turf at y 0 with `lying` in every cell of y 1, and whatever
/// `put` says over it.
fn field(lying: BlockId, put: &[((i32, i32, i32), BlockId)]) -> impl Fn(i32, i32, i32) -> BlockId {
    let put: HashMap<(i32, i32, i32), BlockId> = put.iter().copied().collect();
    move |x, y, z| {
        if let Some(&id) = put.get(&(x, y, z)) {
            return id;
        }
        match y {
            ..=0 => BLOCK_GRASS,
            1 => lying,
            _ => BLOCK_AIR,
        }
    }
}

/// Every box the world gathers for the cell, as the collider asks.
fn boxes(world: &impl Fn(i32, i32, i32) -> BlockId, (x, y, z): (i32, i32, i32)) -> Vec<([f32; 3], [f32; 3])> {
    let mut out = Vec::new();
    crate::geometry::for_each_block_box(world(x, y, z), x, y, z, |dx, dy, dz| world(x + dx, y + dy, z + dz), |min, max| {
        out.push((min, max))
    });
    out
}

#[test]
fn a_table_in_four_eighths_of_snow_stands_in_snow_level_with_the_field() {
    let world = field(snow_layer(4), &[((0, 1, 0), BLOCK_TABLE)]);
    assert_eq!(drift_in(BLOCK_TABLE, |dx, dy, dz| world(dx, 1 + dy, dz)), 4);
    let top = boxes(&world, (0, 1, 0)).iter().map(|(_, max)| max[1]).fold(f32::MIN, f32::max);
    let field_top = boxes(&world, (3, 1, 0)).iter().map(|(_, max)| max[1]).fold(f32::MIN, f32::max);
    assert!(top >= field_top, "the table's cell is collided lower ({top}) than the snow round it ({field_top})");
    let snow = boxes(&world, (0, 1, 0))
        .into_iter()
        .find(|(min, max)| min[0] == 0.0 && max[0] == 1.0 && min[2] == 0.0 && max[2] == 1.0 && min[1] == 1.0);
    assert_eq!(snow.map(|(_, max)| max[1]), Some(1.5), "no snow across the table's cell, level with the field");
}

#[test]
fn a_stool_in_eight_eighths_is_buried_and_walked_over() {
    let world = field(snow_layer(8), &[((0, 1, 0), BLOCK_STOOL)]);
    let top = boxes(&world, (0, 1, 0)).iter().map(|(_, max)| max[1]).fold(f32::MIN, f32::max);
    assert_eq!(top, 2.0, "a stool in a block of snow is not under a whole block of it");
}

#[test]
fn a_tuft_in_a_meadow_of_tufts_still_stands_in_the_snow_of_the_meadow() {
    // Every cell round it a tuft too, and the snow two cells off.
    let mut put = Vec::new();
    for dx in -1..=1 {
        for dz in -1..=1 {
            put.push(((dx, 1, dz), BLOCK_TALL_GRASS));
        }
    }
    let world = field(snow_layer(3), &put);
    assert_eq!(drift_in(BLOCK_TALL_GRASS, |dx, dy, dz| world(dx, 1 + dy, dz)), 3);
}

#[test]
fn a_thing_under_a_roof_or_on_a_shelf_holds_no_snow() {
    // Bare floor round it: under a roof the snowfall never came.
    let world = field(BLOCK_AIR, &[((0, 1, 0), BLOCK_STOOL)]);
    assert_eq!(drift_in(BLOCK_STOOL, |dx, dy, dz| world(dx, 1 + dy, dz)), 0);
    // Nothing under it: a thing hung, not stood.
    let world = field(snow_layer(4), &[((0, 1, 0), BLOCK_STOOL), ((0, 0, 0), BLOCK_AIR)]);
    assert_eq!(drift_in(BLOCK_STOOL, |dx, dy, dz| world(dx, 1 + dy, dz)), 0);
    // Not a wall, not snow, not a part block.
    for id in [BLOCK_STONE, snow_layer(3), BLOCK_SNOW_COVER, dig::lowered(BLOCK_GRASS, 2)] {
        assert!(!holds_drift(id), "{id:#x} took snow into its own cell");
    }
}

#[test]
fn a_thing_between_a_field_and_a_cleared_path_stands_in_snow_between_the_two() {
    // Snow six deep on the -z side, the path cleared on the +z side.
    let put: Vec<_> = (-2..=2).flat_map(|dx| [((dx, 1, 1), BLOCK_AIR), ((dx, 1, 2), BLOCK_AIR)]).collect();
    let world = field(snow_layer(6), &put);
    let depth = drift_in(BLOCK_STOOL, |dx, dy, dz| world(dx, 1 + dy, dz));
    assert!((1..6).contains(&depth), "a stool at the edge of a cleared path stands in {depth} eighths");
}

#[test]
fn a_lip_under_a_layer_is_snow_to_its_top_and_bare_under_the_cover() {
    let lip = dig::lowered(BLOCK_GRASS, 3);
    let world = field(BLOCK_AIR, &[((0, 0, 0), lip), ((0, 1, 0), snow_layer(2))]);
    assert_eq!(fill_from(lip, &world), Some(0.75));
    let filled = boxes(&world, (0, 0, 0));
    assert!(
        filled.iter().any(|&(min, max)| min[1] == 0.75 && max[1] == 1.0),
        "the lip's hollow under a layer is not snow: {filled:?}"
    );
    let covered = field(BLOCK_AIR, &[((0, 0, 0), lip), ((0, 1, 0), BLOCK_SNOW_COVER)]);
    assert_eq!(fill_from(lip, covered), None, "a cover filled the hollow under it");
}

#[test]
fn a_layer_over_a_lip_or_a_slab_is_held_up_by_it() {
    use crate::types::{can_grow_on, needs_support};
    for ground in [dig::lowered(BLOCK_GRASS, 1), dig::lowered(BLOCK_GRASS, 3), BLOCK_THATCH_SLAB] {
        for eighths in 1..=8 {
            let layer = snow_layer(eighths);
            assert!(
                !needs_support(layer) || can_grow_on(layer, ground),
                "a layer of {eighths} over {ground:#x} would be knocked off by the next support check"
            );
        }
        assert!(can_grow_on(BLOCK_SNOW_COVER, ground), "the cover is not held up by {ground:#x}");
    }
    assert_eq!(snow_floor(BLOCK_THATCH_SLAB), Some(0.5));
}

#[test]
fn a_thing_broken_out_of_the_snow_leaves_the_snow_level() {
    let world = field(snow_layer(5), &[((0, 1, 0), BLOCK_STOOL)]);
    assert_eq!(left_behind(BLOCK_STOOL, |dx, dy, dz| world(dx, 1 + dy, dz)), snow_layer(5));
    let bare = field(BLOCK_AIR, &[((0, 1, 0), BLOCK_STOOL)]);
    assert_eq!(left_behind(BLOCK_STOOL, |dx, dy, dz| bare(dx, 1 + dy, dz)), BLOCK_AIR);
}

#[test]
fn a_step_under_a_deep_fall_fills_its_tread_to_its_riser_and_no_further() {
    use crate::types::BLOCK_THATCH_ROOF;
    for eighths in [1u8, 3, 4, 8] {
        let world = field(BLOCK_AIR, &[((0, 0, 0), BLOCK_THATCH_ROOF), ((0, 1, 0), snow_layer(eighths))]);
        let tops: Vec<f32> = boxes(&world, (0, 0, 0)).iter().map(|(_, max)| max[1]).collect();
        let want = 0.5 + f32::from(eighths.min(ON_A_STEP)) / 8.0;
        assert!(tops.contains(&want), "{eighths} eighths over a step: no snow on its tread to {want} ({tops:?})");
        assert!(boxes(&world, (0, 1, 0)).is_empty(), "the layer over a step is a box of its own a block over the tread");
    }
}
