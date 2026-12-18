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

/// "Ямы вокруг растений в снегу 8/8": a field filled to a whole block of
/// snow is the block, not a layer, and a tuft in it took the field's
/// columns for saying nothing and stood in a pit a block deep.
#[test]
fn a_tuft_in_a_field_of_whole_snow_blocks_is_buried_level_with_the_field() {
    let world = field(crate::types::BLOCK_SNOW, &[((0, 1, 0), BLOCK_TALL_GRASS)]);
    assert_eq!(drift_in(BLOCK_TALL_GRASS, |dx, dy, dz| world(dx, 1 + dy, dz)), SNOW_LAYERS);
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
    assert_eq!(fill_from(lip, &world), Some((0.75, 1.0)));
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

/// "Тёмные прямоугольники без снега": a hill meadow of the generator's is a
/// plant in seven cells of ten, and the middle of a patch of them seven
/// across had nothing but plants in its two rings -- so it stood on bare
/// turf in a pit with white walls, under four eighths and under a cover.
#[test]
fn the_middle_of_a_patch_of_plants_seven_across_stands_in_the_snow_of_the_field() {
    let mut put = Vec::new();
    for dx in -3..=3 {
        for dz in -3..=3 {
            put.push(((dx, 1, dz), BLOCK_TALL_GRASS));
        }
    }
    let deep = field(snow_layer(4), &put);
    assert_eq!(drift_in(BLOCK_TALL_GRASS, |dx, dy, dz| deep(dx, 1 + dy, dz)), 4, "the middle of the patch is not in the field's snow");
    let covered = field(BLOCK_SNOW_COVER, &put);
    assert!(
        lies_under_cover(BLOCK_TALL_GRASS, |dx, dy, dz| covered(dx, 1 + dy, dz)),
        "the turf in the middle of the patch is not white under the field's cover"
    );
    let bare = field(BLOCK_AIR, &put);
    assert!(!lies_under_cover(BLOCK_TALL_GRASS, |dx, dy, dz| bare(dx, 1 + dy, dz)), "a patch in a green field is white");
    // And the collider agrees with the picture: the walker is held up there.
    let top = boxes(&deep, (0, 1, 0)).iter().map(|(_, max)| max[1]).fold(f32::MIN, f32::max);
    assert!(top >= 1.5 - 1e-3, "the middle of the patch is collided at {top}, under the field's snow");
}

/// The owner's winter hillside, cell for cell (read off his world at the
/// pits): the meadow's plants stand on turf lips -- a quarter, a half,
/// three quarters down -- with a field four eighths deep on whole turf
/// beside them and a cover on the open lips. Counted in eighths of the
/// plant's own cell, all of that was "nought", and the lip's hollow stayed
/// bare turf under the grass at the bottom of a pit. By the height of the
/// snow round it, the hollow is snow up to the field's surface.
#[test]
fn a_plant_on_a_lip_in_a_hillside_meadow_stands_in_snow_level_with_the_field_round_it() {
    // y 0: turf; y 1: the field's layer, four eighths. The plant's cell is
    // y 1 too, over a lip in y 0 lowered to a quarter.
    let lip = dig::lowered(BLOCK_GRASS, 1);
    let world = field(
        snow_layer(4),
        &[
            ((0, 0, 0), lip),
            ((0, 1, 0), BLOCK_TALL_GRASS),
            // Two open lips beside it under the cover, as the snowfall
            // leaves a lip whose hollow is deeper than the snow.
            ((1, 0, 0), lip),
            ((1, 1, 0), BLOCK_SNOW_COVER),
            ((0, 0, 1), lip),
            ((0, 1, 1), BLOCK_SNOW_COVER),
        ],
    );
    let filled = fill_from(lip, &world).expect("the lip under the plant holds no snow");
    assert_eq!(filled.0, 0.25, "the hollow's snow starts off the lip's top");
    // Six of the eight round it are the field at half a cell over the
    // plant's floor, two the cover on lips three quarters under it: the
    // snow round it stands a fifth of a cell over its floor, so the hollow
    // is full and the plant's own cell holds two eighths.
    assert_eq!(filled.1, 1.0, "the hollow under the plant is filled only to {}", filled.1);
    assert_eq!(drift_in(BLOCK_TALL_GRASS, |dx, dy, dz| world(dx, 1 + dy, dz)), 2);
    let top = boxes(&world, (0, 0, 0)).iter().map(|(_, max)| max[1]).fold(f32::MIN, f32::max);
    assert_eq!(top, 1.0, "the collider stops at {top} in the lip's hollow");
    // With the field a cell lower and only covers round it, the hollow is
    // filled part way, to the field's surface.
    let lower = |x: i32, y: i32, z: i32| match (x, y, z) {
        (0, 0, 0) => lip,
        (0, 1, 0) => BLOCK_TALL_GRASS,
        (_, ..=-1, _) => BLOCK_GRASS,
        (_, 0, _) => snow_layer(4),
        _ => BLOCK_AIR,
    };
    let part = fill_from(lip, lower).expect("a lip over a lower field holds no snow");
    assert!((part.1 - 0.5).abs() < 1e-4, "the hollow over a field half a cell deep is filled to {}", part.1);
}

/// A tuft no taller than the snow round it is under the snow; a taller one
/// sticks out. On the generator's lips the snow over the turf is deeper than
/// the field's by the lip, and a tuft there goes under first.
#[test]
fn a_plant_shorter_than_the_snow_round_it_is_under_it_and_a_taller_one_sticks_out() {
    let cell = [0, 1, 0];
    let height = crate::plant_spot::spot(cell, BLOCK_TALL_GRASS).height;
    let at = |lying: BlockId, ground: BlockId| {
        let world = field(lying, &[((0, 1, 0), BLOCK_TALL_GRASS), ((0, 0, 0), ground)]);
        buried(BLOCK_TALL_GRASS, cell, |dx, dy, dz| world(dx, 1 + dy, dz))
    };
    for eighths in 1..=8u8 {
        let snow = f32::from(eighths) / 8.0;
        assert_eq!(at(snow_layer(eighths), BLOCK_GRASS), height <= snow, "a tuft {height} tall in {eighths} eighths");
    }
    assert!(!at(BLOCK_SNOW_COVER, BLOCK_GRASS), "a cover buried a tuft");
    assert!(!at(BLOCK_AIR, BLOCK_GRASS), "bare ground buried a tuft");
    // Three quarters down a lip, four eighths of field is a block and a
    // quarter over the tuft's roots.
    assert!(at(snow_layer(4), dig::lowered(BLOCK_GRASS, 1)), "a tuft three quarters down a lip stood out of the field's snow");
}

/// "Снег на кустах: сбоку снег, а сверху нет." A bush in a snowed meadow
/// stood in a square pit: the field's white walls round it, bare turf at
/// the bottom, because a crown was "not a thing in a field" and held no
/// snow. Under a bush there is snow, less than in the open: the canopy took
/// some of the fall. A leaf on a trunk -- a tree's crown -- is not on the
/// ground and holds none.
#[test]
fn a_bush_in_a_snowed_meadow_stands_in_snow_shallower_than_the_field_round_it() {
    use crate::types::{BLOCK_BUSH_LEAVES, BLOCK_LOG};
    for eighths in [2u8, 4, 8] {
        let world = field(snow_layer(eighths), &[((0, 1, 0), BLOCK_BUSH_LEAVES), ((0, 2, 0), BLOCK_BUSH_LEAVES)]);
        let under = drift_in(BLOCK_BUSH_LEAVES, |dx, dy, dz| world(dx, 1 + dy, dz));
        assert!(under > 0, "a bush in {eighths} eighths stands in a pit of bare turf");
        assert!(under < eighths, "the snow under a bush is as deep as the open field's ({under} of {eighths})");
        let top = boxes(&world, (0, 1, 0)).iter().map(|(_, max)| max[1]).fold(f32::MIN, f32::max);
        assert!(top >= 1.0, "the collider lost the bush itself: {top}");
    }
    let bare = field(BLOCK_AIR, &[((0, 1, 0), BLOCK_BUSH_LEAVES)]);
    assert_eq!(drift_in(BLOCK_BUSH_LEAVES, |dx, dy, dz| bare(dx, 1 + dy, dz)), 0, "snow under a bush in a green meadow");
    let crown = field(snow_layer(4), &[((0, 1, 0), BLOCK_LOG), ((0, 2, 0), BLOCK_BUSH_LEAVES)]);
    assert_eq!(drift_in(BLOCK_BUSH_LEAVES, |dx, dy, dz| crown(dx, 2 + dy, dz)), 0, "a crown on its trunk holds a drift");
}

/// **A bush sunk in a hollow** -- three cells tall, its foot walled in by
/// earth and the meadow's snow round its second cell, as the owner's
/// thickets stand on a chalk hillside: the second cell holds the snow (on the
/// leaves under it), and the top wears the cap. Asked only at the foot, both
/// found earth and nothing else, and the bush stood in the pit one cell up.
#[test]
fn a_bush_sunk_in_a_hollow_holds_the_snow_at_the_meadows_level_and_wears_a_cap() {
    use crate::types::BLOCK_BUSH_LEAVES;
    let world = field(
        snow_layer(4),
        &[((0, 0, 0), BLOCK_BUSH_LEAVES), ((0, 1, 0), BLOCK_BUSH_LEAVES), ((0, 2, 0), BLOCK_BUSH_LEAVES)],
    );
    assert_eq!(drift_in(BLOCK_BUSH_LEAVES, &world), 0, "snow in the bush's foot, walled in by earth");
    let level = drift_in(BLOCK_BUSH_LEAVES, |dx, dy, dz| world(dx, 1 + dy, dz));
    assert!((1..4).contains(&level), "the bush's cell at the meadow's level holds {level} eighths of the field's four");
    assert_eq!(cap_on(BLOCK_BUSH_LEAVES, |dx, dy, dz| world(dx, 2 + dy, dz)), Some(ON_A_CROWN), "no cap on a bush in a hollow");
}

/// **A bush carries a cap of snow on its top** when the meadow round its
/// foot is under snow: thin, never more than [`ON_A_CROWN`], and none on a
/// bush in a green meadow, none on the bush's lower cells and none on a
/// tree's crown, which stands on its trunk and not on the snow.
#[test]
fn a_bush_carries_a_cap_of_snow_on_its_top_and_nowhere_else() {
    use crate::types::{BLOCK_BUSH_LEAVES, BLOCK_LOG};
    let bush = [((0, 1, 0), BLOCK_BUSH_LEAVES), ((0, 2, 0), BLOCK_BUSH_LEAVES)];
    for eighths in [1u8, 4, 8] {
        let world = field(snow_layer(eighths), &bush);
        let cap = cap_on(BLOCK_BUSH_LEAVES, |dx, dy, dz| world(dx, 2 + dy, dz));
        assert_eq!(cap, Some(eighths.min(ON_A_CROWN)), "the cap on a bush in {eighths} eighths");
        assert_eq!(cap_on(BLOCK_BUSH_LEAVES, |dx, dy, dz| world(dx, 1 + dy, dz)), None, "a cap inside the bush");
    }
    let covered = field(BLOCK_SNOW_COVER, &bush);
    assert_eq!(cap_on(BLOCK_BUSH_LEAVES, |dx, dy, dz| covered(dx, 2 + dy, dz)), Some(1), "no cap on a bush under the cover");
    let green = field(BLOCK_AIR, &bush);
    assert_eq!(cap_on(BLOCK_BUSH_LEAVES, |dx, dy, dz| green(dx, 2 + dy, dz)), None, "a cap on a bush in a green meadow");
    let crown = field(snow_layer(4), &[((0, 1, 0), BLOCK_LOG), ((0, 2, 0), BLOCK_BUSH_LEAVES)]);
    assert_eq!(cap_on(BLOCK_BUSH_LEAVES, |dx, dy, dz| crown(dx, 2 + dy, dz)), None, "a cap on a crown on its trunk");
}
