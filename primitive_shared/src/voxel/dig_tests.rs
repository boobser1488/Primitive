use super::*;

#[test]
fn the_first_swing_at_turf_mows_it_the_second_lifts_the_sod_and_the_earth_comes_away_in_quarters() {
    use crate::types::{BLOCK_DIRT, BLOCK_GRASS};
    let cut = next_bite(BLOCK_GRASS, Side::PosY).expect("turf came away whole");
    assert!(crate::garden::is_mown(cut), "the first swing at a meadow did not take the grass off it");
    assert!(
        swing_seconds(BLOCK_GRASS, None).unwrap() < swing_seconds(cut, None).unwrap(),
        "mowing took as long as lifting the sod"
    );
    let peeled = next_bite(cut, Side::PosY).expect("mown turf came away whole");
    assert_eq!(peeled, BLOCK_DIRT, "the second swing left something other than the earth under the grass");
    // ...and a mown lip lifts to the earth of the lip's own height.
    for quarters in 1..SLICES {
        let lip = crate::garden::mown(lowered(BLOCK_GRASS, quarters)).unwrap();
        assert_eq!(next_bite(lip, Side::PosY), Some(lowered(BLOCK_DIRT, quarters)), "a mown lip of {quarters} lifted wrong");
    }
    let mut block = peeled;
    let mut swings = 0;
    while let Some(next) = next_bite(block, Side::PosY) {
        block = next;
        swings += 1;
    }
    assert_eq!(swings, SLICES as usize - 1, "the earth under the turf did not come away a quarter at a time");
}

#[test]
fn a_swing_at_turf_under_a_stone_lifts_the_sod_and_mows_no_grass_that_is_not_drawn() {
    use crate::types::{
        BLOCK_AIR, BLOCK_ASH, BLOCK_DIRT, BLOCK_DRY_TURF, BLOCK_FLINT, BLOCK_GRASS, BLOCK_PEBBLE, BLOCK_SNOW_COVER, BLOCK_STONE,
        BLOCK_TALL_GRASS,
    };
    // Under open air, and under ash or a cover of snow (a swept path is still a
    // lawn, `garden::presses_the_turf`), the first swing from above mows.
    for over in [BLOCK_AIR, BLOCK_ASH, BLOCK_SNOW_COVER] {
        assert!(mows(BLOCK_GRASS, Side::PosY, over), "the grass under {} was not mown", crate::types::block_name(over));
        assert_eq!(next_bite_under(BLOCK_GRASS, Side::PosY, over), next_bite(BLOCK_GRASS, Side::PosY));
    }
    // Under a pebble, a flint, a tuft or a stone the meadow draws no blades,
    // and the swing goes to the sod.
    for over in [BLOCK_PEBBLE, BLOCK_FLINT, BLOCK_TALL_GRASS, BLOCK_STONE] {
        let name = crate::types::block_name(over);
        assert!(!mows(BLOCK_GRASS, Side::PosY, over), "a swing at the turf under a {name} mowed grass that is not drawn");
        assert_eq!(next_bite_under(BLOCK_GRASS, Side::PosY, over), Some(BLOCK_DIRT), "the turf under a {name} did not give up its sod");
        let dry = next_bite_under(BLOCK_DRY_TURF, Side::PosY, over);
        assert!(dry.is_some() && dry != crate::garden::mown(BLOCK_DRY_TURF), "the dry turf under a {name} was only mown");
    }
    // A swing at the side of a meadow's edge is never a mow.
    for side in [Side::PosX, Side::NegX, Side::PosZ, Side::NegZ, Side::NegY] {
        assert!(!mows(BLOCK_GRASS, side, BLOCK_AIR), "a swing at the {side:?} face of a turf was taken for a mow");
    }
}

#[test]
fn turf_struck_from_the_side_loses_earth_off_that_face_and_not_its_grass() {
    use crate::types::{BLOCK_DIRT, BLOCK_GRASS};
    for side in [Side::PosX, Side::NegX, Side::PosZ, Side::NegZ, Side::NegY] {
        let bitten = next_bite(BLOCK_GRASS, side).expect("turf came away whole from the side");
        assert_eq!(block_kind(bitten), BLOCK_DIRT, "a swing at the wall of a pit took the grass off the top");
        assert_eq!(bite(bitten), Some((side, 1)), "the quarter did not come off the face that was struck");
    }
}
#[test]
fn a_turf_lip_is_turf_lowered_from_the_top_and_from_nowhere_else() {
    use crate::types::{can_grow_on, collision_height, has_full_top, is_known_block, BLOCK_GRASS, BLOCK_TALL_GRASS};
    for quarters in 1..SLICES {
        let lip = lowered(BLOCK_GRASS, quarters);
        assert!(is_turf_lip(lip), "{quarters} quarters of turf is not a lip");
        assert_eq!(block_kind(lip), BLOCK_GRASS, "the lip stopped being grass");
        assert_eq!(collision_height(lip), f32::from(quarters) / f32::from(SLICES), "the lip is not as tall as it is drawn");
        assert!(is_known_block(lip), "the server would refuse the generator's own lip");
        // Ground for a tuft, not a floor to set a thing on.
        assert!(can_grow_on(BLOCK_TALL_GRASS, lip), "the meadow's grass will not root in its own lip");
        assert!(!has_full_top(lip), "a lip is a floor for a torch");
    }
    assert_eq!(lowered(BLOCK_GRASS, SLICES), BLOCK_GRASS, "a lip of the whole height is the whole block");
    // Turf bitten from a side is an id nobody writes, and a claim.
    let sideways = BLOCK_GRASS | DUG | (Side::PosX.code() << VARIANT_SHIFT);
    assert!(!is_dug(sideways));
    assert!(!is_known_block(sideways), "turf cut from the side was accepted");
}

#[test]
fn snow_and_ash_lie_on_every_lowered_top_at_its_own_height_and_nothing_that_stands_does() {
    // **"Every lip of every hillside stays a green stripe in a white
    // field."** A coating lies on the lip's real top (`types::rest_drop`),
    // on turf and on the earth left when the sod is lifted, and on a floor
    // dug down; a torch, a stone and a chair still want a whole floor.
    use crate::types::{
        can_grow_on, coating_rests_at, faced, rest_drop, Facing, BLOCK_ASH, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAF_LITTER,
        BLOCK_PLANK_STAIRS, BLOCK_SNOW_COVER, BLOCK_STONE, BLOCK_TORCH,
    };
    for quarters in 1..SLICES {
        let top = f32::from(quarters) / f32::from(SLICES);
        let turf = lowered(BLOCK_GRASS, quarters);
        let earth = next_bite(turf, Side::PosY).and_then(|cut| next_bite(cut, Side::PosY)).expect("the sod comes off a lip");
        for ground in [turf, earth, lowered(BLOCK_STONE, quarters)] {
            assert_eq!(coating_rests_at(ground), Some(top), "a coating on {ground:#x} does not rest on its top");
            for coating in [BLOCK_SNOW_COVER, BLOCK_ASH] {
                assert!(can_grow_on(coating, ground), "{coating} will not lie on {quarters} quarters of {ground:#x}");
                assert_eq!(rest_drop(coating, ground), 1.0 - top, "{coating} is not drawn on the top of {ground:#x}");
            }
            assert!(!crate::types::has_full_top(ground), "{quarters} quarters became a floor to stand a torch on");
        }
        // Litter keeps its own ground rule: the wood's earth, not stone.
        assert!(can_grow_on(BLOCK_LEAF_LITTER, earth) && !can_grow_on(BLOCK_LEAF_LITTER, lowered(BLOCK_STONE, quarters)));
    }
    // A whole top is where it always was; a step is two levels and takes
    // no sheet; nothing standing is lowered.
    assert_eq!(rest_drop(BLOCK_SNOW_COVER, BLOCK_GRASS), 0.0);
    assert_eq!(rest_drop(BLOCK_TORCH, lowered(BLOCK_GRASS, 2)), 0.0, "a thing that stands was lowered");
    let step = faced(BLOCK_PLANK_STAIRS, Facing::West);
    // ...and the snow on a step is its tread's (`drift::on_the_tread`): a
    // roof of steps under snow, which the owner asked for. Ash still not.
    assert!(coating_rests_at(step).is_none() && !can_grow_on(BLOCK_ASH, step), "ash lay across a step");
    assert!(can_grow_on(BLOCK_SNOW_COVER, step), "the snow on a roof of steps is knocked off by the next support check");
    assert!(!can_grow_on(BLOCK_SNOW_COVER, next_bite(BLOCK_DIRT, Side::PosX).unwrap()), "snow lay on a ledge bitten from the side");
}

#[test]
fn a_plant_on_a_lip_stands_on_the_lip_and_the_top_of_a_tall_one_goes_down_with_it() {
    use crate::types::{
        can_grow_on, stand_drop, BLOCK_AIR, BLOCK_FIREWEED, BLOCK_FLOWER, BLOCK_GRASS, BLOCK_KELP, BLOCK_SAND,
        BLOCK_TALL_GRASS, BLOCK_TORCH, PLANT_TOP,
    };
    for quarters in 1..SLICES {
        let lip = lowered(BLOCK_GRASS, quarters);
        let drop = 1.0 - f32::from(quarters) / f32::from(SLICES);
        for plant in [BLOCK_TALL_GRASS, BLOCK_FLOWER, BLOCK_FIREWEED] {
            assert!(can_grow_on(plant, lip), "{plant} will not grow on {quarters} quarters of turf");
            assert_eq!(stand_drop(plant, lip, BLOCK_AIR), drop, "{plant} hangs over {quarters} quarters of turf");
        }
        assert_eq!(stand_drop(BLOCK_FIREWEED | PLANT_TOP, BLOCK_FIREWEED, lip), drop, "the stalk parted at its seam");
        assert_eq!(stand_drop(BLOCK_KELP, lowered(BLOCK_SAND, quarters), BLOCK_AIR), 0.0, "kelp came off its stem");
    }
    assert_eq!(stand_drop(BLOCK_FLOWER, BLOCK_GRASS, BLOCK_AIR), 0.0, "a flower on a whole turf was lowered");
    assert_eq!(stand_drop(BLOCK_TORCH, lowered(BLOCK_GRASS, 2), BLOCK_AIR), 0.0, "a thing that stands was lowered");
}

#[test]
fn the_swing_after_the_mow_at_a_turf_lip_lifts_the_sod_and_leaves_earth_as_high_as_the_lip() {
    use crate::types::{collision_height, BLOCK_DIRT, BLOCK_GRASS};
    for quarters in 1..SLICES {
        let lip = lowered(BLOCK_GRASS, quarters);
        let earth = next_bite(lip, Side::NegX).and_then(|cut| next_bite(cut, Side::NegX)).expect("the sod came away with the earth under it");
        assert_eq!(block_kind(earth), BLOCK_DIRT, "the lip did not lose its grass to the spade");
        assert_eq!(collision_height(earth), collision_height(lip), "lifting the sod changed the height of the ground");
        assert!(!is_turf_lip(earth));
    }
}

use crate::types::{
    is_known_block, BLOCK_COBBLESTONE, BLOCK_GRANITE, BLOCK_LOG, BLOCK_PLANKS, BLOCK_SAND, BLOCK_STONE,
    BLOCK_TABLE,
};

#[test]
fn a_block_dug_from_the_side_loses_its_slices_toward_the_digger() {
    // Worked from the +X face: what is left stands in the low x of the
    // cell and gets thinner, so the wall recedes away from the digger.
    let mut block = BLOCK_STONE;
    let mut widths = Vec::new();
    for _ in 0..SLICES {
        match next_bite(block, Side::PosX) {
            Some(next) => {
                block = next;
                let (min, max) = bite_box(block).expect("a bitten block has a box");
                assert_eq!(min, [0.0, 0.0, 0.0], "the rock stays against the far face");
                assert_eq!(max[1], 1.0, "a side bite takes nothing off the height");
                assert_eq!(max[2], 1.0);
                widths.push(max[0]);
            }
            None => widths.push(0.0),
        }
    }
    assert_eq!(widths, vec![0.75, 0.5, 0.25, 0.0], "four equal slices");
}

#[test]
fn every_quarter_but_the_last_is_a_slice_and_nothing_else_is() {
    let mut block = BLOCK_GRANITE;
    let mut slices = 0;
    while let Some(next) = next_bite(block, Side::NegZ) {
        assert!(took_a_slice(block, next), "quarter {} came off unheard", slices + 1);
        block = next;
        slices += 1;
    }
    assert_eq!(slices, usize::from(SLICES) - 1, "the last quarter is the break, not a slice");
    // Setting a block down, a block staying what it was, and a different
    // rock arriving in a bitten cell are none of them a slice.
    assert!(!took_a_slice(crate::types::BLOCK_AIR, BLOCK_STONE));
    assert!(!took_a_slice(block, block));
    assert!(!took_a_slice(BLOCK_STONE, next_bite(BLOCK_GRANITE, Side::PosX).unwrap()));
}

#[test]
fn the_cut_face_is_the_one_the_digger_is_looking_at() {
    for (side, face) in [
        (Side::PosX, (0, 1)),
        (Side::NegX, (0, -1)),
        (Side::PosY, (1, 1)),
        (Side::NegY, (1, -1)),
        (Side::PosZ, (2, 1)),
        (Side::NegZ, (2, -1)),
    ] {
        let bitten = next_bite(BLOCK_STONE, side).unwrap();
        assert_eq!(cut_face(bitten), Some(face), "{side:?}");
        // ...and the box ends on exactly that face: its far side is
        // where the pick has got to, not the wall of the cell.
        let (min, max) = bite_box(bitten).unwrap();
        let (axis, sign) = face;
        let edge = if sign > 0 { max[axis] } else { min[axis] };
        assert!(edge > 0.0 && edge < 1.0, "{side:?} cut face stands at {edge}");
    }
    assert_eq!(cut_face(BLOCK_STONE), None, "a whole block has no cut face");
}

#[test]
fn a_floor_is_dug_downward_and_a_ceiling_upward() {
    let floor = next_bite(BLOCK_STONE, Side::PosY).unwrap();
    let (min, max) = bite_box(floor).unwrap();
    assert_eq!((min[1], max[1]), (0.0, 0.75), "a floor sinks under the digger");
    let ceiling = next_bite(BLOCK_STONE, Side::NegY).unwrap();
    let (min, max) = bite_box(ceiling).unwrap();
    assert_eq!((min[1], max[1]), (0.25, 1.0), "a ceiling climbs away from them");
}

#[test]
fn a_bite_keeps_the_face_it_was_started_at() {
    let first = next_bite(BLOCK_GRANITE, Side::PosZ).unwrap();
    let second = next_bite(first, Side::NegX).unwrap();
    assert_eq!(bite(second).unwrap().0, Side::PosZ, "the face does not move");
    assert_eq!(bite(second).unwrap().1, 2);
}

#[test]
fn the_whole_block_comes_back_out_of_every_bite() {
    for kind in [BLOCK_STONE, BLOCK_GRANITE, BLOCK_COBBLESTONE, BLOCK_DIRT] {
        let mut block = kind;
        while let Some(next) = next_bite(block, Side::NegZ) {
            block = next;
            assert_eq!(whole(block), kind, "a bite never changes what the block is");
            assert_eq!(block_kind(block), kind);
        }
    }
}

#[test]
fn plants_furniture_timber_and_a_pebble_on_the_ground_are_not_dug_in_slices() {
    for whole_block in [BLOCK_LOG, BLOCK_TABLE, crate::types::BLOCK_PEBBLE] {
        assert!(!digs_in_slices(whole_block), "block {whole_block} should come away whole");
        assert!(next_bite(whole_block, Side::PosX).is_none());
    }
}

#[test]
fn the_total_time_to_take_a_block_apart_is_what_it_always_was() {
    for block in [BLOCK_STONE, BLOCK_GRANITE, BLOCK_DIRT, BLOCK_COBBLESTONE] {
        for tool in [None, Some(crate::types::BLOCK_COPPER_PICKAXE)] {
            let Some(whole_time) = crate::types::break_seconds_with(block, tool) else {
                continue;
            };
            let swing = swing_seconds(block, tool).unwrap();
            let total: f32 = (0..SLICES).map(|_| swing).sum();
            assert!(
                (total - whole_time).abs() < 1e-4,
                "block {block}: {SLICES} swings of {swing} make {total}, not {whole_time}"
            );
            // ...and a block part-way through is quoted the same
            // swing, so a dig that changes tools mid-way is still the
            // same arithmetic.
            let bitten = next_bite(block, Side::PosX).unwrap();
            assert_eq!(swing_seconds(bitten, tool), Some(swing));
        }
    }
}

#[test]
fn the_block_is_given_up_on_the_last_slice_and_on_no_other() {
    // "Drop what the block drops when the last piece goes, not
    // before." `None` is the caller's signal to run the break path --
    // the drop, the tool's wear, the collapse -- and it has to come
    // exactly once, on the swing that empties the cell.
    for kind in [BLOCK_STONE, BLOCK_GRANITE, BLOCK_COBBLESTONE, BLOCK_DIRT, BLOCK_SAND] {
        let mut block = kind;
        let mut breaks = 0;
        for swing in 1..=SLICES {
            match next_bite(block, Side::PosX) {
                Some(next) => {
                    assert!(swing < SLICES, "swing {swing} of {SLICES} still left rock");
                    block = next;
                }
                None => breaks += 1,
            }
        }
        assert_eq!(breaks, 1, "block {kind} asked to be broken {breaks} times in {SLICES} swings");
    }
}

#[test]
fn a_half_dug_floor_is_as_tall_as_what_is_left_of_it() {
    // What the player stands on, what the server's ground probe finds
    // and what an animal's footing reads are one number
    // (`types::collision_height`), and a floor dug downward has to
    // move it -- otherwise every body in the world hovers over the
    // hole. A wall dug sideways must *not* move it: its top is where
    // it always was.
    use crate::types::{collision_height, has_full_top, is_collidable};
    let floor = next_bite(BLOCK_STONE, Side::PosY).unwrap();
    assert_eq!(collision_height(floor), 0.75);
    let wall = next_bite(BLOCK_STONE, Side::PosX).unwrap();
    assert_eq!(collision_height(wall), 1.0, "a side bite is not a lower floor");
    for block in [floor, wall] {
        assert!(is_collidable(block), "a block with rock left in it stops a body");
        assert!(!has_full_top(block), "nothing is set down on a block being quarried");
    }
}

#[test]
fn a_bite_is_a_block_the_anti_cheat_knows_and_an_invented_one_is_not() {
    let bitten = next_bite(BLOCK_STONE, Side::NegY).unwrap();
    assert!(is_known_block(bitten), "the server writes this id on every swing");
    // The two values of the variant field that name no face, and the
    // flag on something nobody quarries.
    assert!(!is_known_block(BLOCK_STONE | DUG | (6 << VARIANT_SHIFT)));
    assert!(!is_known_block(BLOCK_STONE | DUG | (7 << VARIANT_SHIFT)));
    // Not a log: a carried log spends the same bit on being wet
    // (`wet`), which is a thing a log can be.
    assert!(!is_known_block(BLOCK_PLANKS | DUG));
}

#[test]
fn no_save_ever_written_reads_back_as_a_bite() {
    // Every id in the game without the flag is whole, and that is the
    // whole of the migration: a mossy boulder, a sooty cobble and a
    // 1.3 drift of sand with a depth still in its variant field.
    for id in [
        crate::ground::with_moss(BLOCK_STONE),
        crate::ground::with_moss(BLOCK_COBBLESTONE),
        BLOCK_COBBLESTONE | (2 << VARIANT_SHIFT),
        BLOCK_SAND | (3 << VARIANT_SHIFT),
        BLOCK_DIRT,
    ] {
        assert!(!is_dug(id), "id {id} is not a bite");
        assert_eq!(left(id), 1.0);
        assert!(bite_box(id).is_none());
    }
}

/// **Eight depths of fallen snow, each its own id, each read back as the
/// depth it was written, each a known block, and the quarters a 1.5 world
/// saved read as the same depths they were.** Eight eighths is a whole cube
/// of snow that is still a layer, so a thaw can take it; never the peak's
/// plain block of snow.
#[test]
fn every_eighth_of_fallen_snow_is_its_own_known_id_and_the_old_quarters_read_the_same() {
    use crate::types::{collision_height, is_known_block, BLOCK_SNOW};
    let mut ids = Vec::new();
    for eighths in 1..=SNOW_LAYERS {
        let id = snow_layer(eighths);
        assert_eq!(snow_eighths(id), Some(eighths), "{eighths} eighths read back as {:?}", snow_eighths(id));
        assert!(is_snow_layer(id) && is_known_block(id), "{eighths} eighths is not a known layer: {id:#x}");
        assert_eq!(left(id), f32::from(eighths) / 8.0);
        assert_eq!(collision_height(id), f32::from(eighths) / 8.0, "{eighths} eighths collides at another height");
        assert_ne!(id, BLOCK_SNOW, "a whole drift is the peak's block of snow");
        ids.push(id);
    }
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 8, "two depths share an id");
    for quarters in 1..SLICES {
        assert_eq!(snow_eighths(lowered(BLOCK_SNOW, quarters)), Some(quarters * 2), "{quarters} quarters of a 1.5 save");
    }
    assert_eq!(snow_eighths(BLOCK_SNOW), None);
    assert_eq!(thinner_snow(snow_layer(1)), Some(crate::types::BLOCK_SNOW_COVER));
    assert_eq!(thinner_snow(crate::types::BLOCK_SNOW_COVER), Some(crate::types::BLOCK_AIR));
    assert_eq!(thinner_snow(BLOCK_SNOW), None, "the thaw may take a peak's snow");
}

/// **Deep snow slows a walker**: under half a block a stride goes through to
/// the ground at the cover's pace, from half a block it is a wade, and a
/// deeper drift is never faster than a shallower one.
#[test]
fn deep_snow_slows_a_walker_and_a_dusting_does_not() {
    use crate::types::{surface_drag, surface_drag_shod, BLOCK_SNOW_COVER};
    let cover = surface_drag(BLOCK_SNOW_COVER);
    for eighths in 1..crate::types::DEEP_SNOW_EIGHTHS {
        assert!(surface_drag(snow_layer(eighths)) >= cover, "{eighths} eighths drags like a drift");
    }
    let half = surface_drag(snow_layer(crate::types::DEEP_SNOW_EIGHTHS));
    assert!(half <= 0.75, "half a block of snow leaves {half} of a stride");
    for eighths in 1..SNOW_LAYERS {
        assert!(surface_drag(snow_layer(eighths + 1)) <= surface_drag(snow_layer(eighths)));
    }
    assert!(surface_drag_shod(snow_layer(8), true) >= crate::types::SNOWSHOE_DRAG, "a snowshoe sank in a deep drift");
}

/// **A print in a drift lies on the drift's top, and the deeper the drift
/// the deeper the print** (`tracks::print_height`, `print_depth`). A print's
/// height was read off the snow block's row, a whole block tall, so no print
/// was ever found in a drift at all.
#[test]
fn a_print_lies_on_a_drift_s_top_and_goes_deeper_the_deeper_the_drift() {
    use crate::tracks::{print_depth, print_height, surface_under};
    let mut last = print_depth(crate::types::BLOCK_SNOW_COVER);
    for eighths in 1..=SNOW_LAYERS {
        let drift = snow_layer(eighths);
        let top = 10.0 + f32::from(eighths) / 8.0;
        assert_eq!(print_height(10, drift), top);
        let found =
            surface_under((0.5, f64::from(top), 0.5), |_, y, _| Some(if y == 10 { drift } else { crate::types::BLOCK_AIR }));
        assert_eq!(found.map(|(cell, _, _)| cell), Some(10), "no print in a drift {eighths} eighths deep");
        let depth = print_depth(drift);
        assert!(depth > last, "a print in {eighths} eighths is no deeper than in less");
        last = depth;
    }
    assert!(last <= crate::tracks::DEEPEST_PRINT);
}
