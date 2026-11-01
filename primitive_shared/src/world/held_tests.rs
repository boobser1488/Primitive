use super::*;
use crate::types::{ChunkPos, BLOCK_BIRCH_LOG, BLOCK_DIRT, BLOCK_STONE, CHUNK_VOLUME};

fn log(axis: Axis) -> BlockId {
    crate::hollow::hollow_log(crate::types::BLOCK_LOG, axis).expect("an oak hollow log")
}

#[test]
fn a_hollow_log_lets_water_through_its_two_ends_and_through_nothing_else() {
    for axis in [Axis::X, Axis::Z] {
        let id = log(axis);
        let ends: [(i32, i32, i32); 2] = if axis == Axis::X { [(1, 0, 0), (-1, 0, 0)] } else { [(0, 0, 1), (0, 0, -1)] };
        for step in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            let open = ends.contains(&step);
            assert_eq!(passes(id, BLOCK_WATER, step), open, "out of a log along {axis:?} toward {step:?}");
            let back = (-step.0, -step.1, -step.2);
            assert_eq!(passes(BLOCK_WATER, id, back), open, "into a log along {axis:?} from {step:?}");
        }
    }
    // Two logs end to end are one tube; side by side they are two walls.
    assert!(passes(log(Axis::X), log(Axis::X), (1, 0, 0)));
    assert!(!passes(log(Axis::X), log(Axis::X), (0, 0, 1)));
    assert!(!passes(log(Axis::X), log(Axis::Z), (1, 0, 0)), "an end into another log's flank");
    // Plain water and air are open every way, as they always were.
    assert!(passes(BLOCK_WATER, BLOCK_AIR, (0, -1, 0)));
}

#[test]
fn a_hollow_log_put_in_water_keeps_it_and_taken_out_leaves_it() {
    for depth in 1..=fluid::SOURCE_DEPTH {
        let water = fluid::with_depth(depth);
        assert_eq!(kept_from(water), depth, "a log laid in {depth} eighths of water kept {}", kept_from(water));
        assert_eq!(left_behind(depth), water, "a log holding {depth} eighths left something else");
        assert_eq!(water_in(log(Axis::X), depth), depth);
    }
    assert_eq!(kept_from(BLOCK_AIR), 0);
    assert_eq!(kept_from(crate::types::BLOCK_KELP), 0, "a log laid in kelp kept the kelp's water");
    assert_eq!(left_behind(0), BLOCK_AIR, "a dry log taken away left water");
    // The flow writes a holder back as itself, and water as water.
    assert_eq!(refilled(log(Axis::Z), 3), log(Axis::Z));
    assert_eq!(refilled(BLOCK_WATER, 3), fluid::with_depth(3));
    assert_eq!(refilled(BLOCK_WATER, 0), BLOCK_AIR);
}

#[test]
fn a_generated_log_holds_the_pool_it_was_laid_in_and_no_other_water() {
    let mut chunk = Chunk { pos: ChunkPos::new(0, 0), blocks: vec![BLOCK_AIR; CHUNK_VOLUME] };
    let fill = |chunk: &mut Chunk, x: usize, y: usize, z: usize, id: BlockId| chunk.blocks[Chunk::index(x, y, z)] = id;
    for z in 0..16 {
        for x in 0..16 {
            fill(&mut chunk, x, 9, z, BLOCK_DIRT);
        }
    }
    // A pool along x at y 10, from x 2 to 8, with a log in the middle of it.
    for x in 2..=8 {
        fill(&mut chunk, x, 10, 5, BLOCK_WATER);
    }
    fill(&mut chunk, 5, 10, 5, log(Axis::X));
    // A log lying across a channel: water at both its flanks, none at its ends.
    for z in 8..=12 {
        fill(&mut chunk, 11, 10, z, BLOCK_WATER);
    }
    fill(&mut chunk, 11, 10, 10, log(Axis::X));
    // A log on dry ground, and one on the chunk's edge with the pool beyond it.
    fill(&mut chunk, 3, 10, 13, log(Axis::Z));
    fill(&mut chunk, 0, 10, 2, log(Axis::X));
    fill(&mut chunk, 1, 10, 2, BLOCK_STONE);
    let held = generated(&chunk);
    assert_eq!(held, vec![(Chunk::index(5, 10, 5) as u32, fluid::SOURCE_DEPTH)], "the wrong logs hold water: {held:?}");
    // The birch is no different from the oak.
    fill(&mut chunk, 5, 10, 5, crate::hollow::hollow_log(BLOCK_BIRCH_LOG, Axis::X).unwrap());
    assert_eq!(generated(&chunk).len(), 1);
}

#[test]
fn a_chunks_held_cells_stay_sorted_and_nought_is_no_entry() {
    let mut cells = HeldCells::new();
    set_level(&mut cells, 40, 3);
    set_level(&mut cells, 7, 8);
    set_level(&mut cells, 900, 1);
    assert_eq!(cells, vec![(7, 8), (40, 3), (900, 1)]);
    assert_eq!(level_at(&cells, 40), 3);
    assert_eq!(level_at(&cells, 41), 0);
    set_level(&mut cells, 40, 0);
    set_level(&mut cells, 41, 0);
    assert_eq!(cells, vec![(7, 8), (900, 1)]);
    set_level(&mut cells, 7, 5);
    assert_eq!(level_at(&cells, 7), 5);
}

#[test]
fn a_floor_part_way_up_its_cell_holds_water_over_its_top_and_nowhere_else() {
    use crate::dig;
    use crate::types::BLOCK_GRASS;
    // A quarter, a half and three quarters left: the water's floor is at six,
    // four and two eighths, and there is room for the rest of the cell.
    for (quarters, top) in [(3u8, 6u8), (2, 4), (1, 2)] {
        for block in [dig::lowered(BLOCK_DIRT, quarters), dig::lowered(BLOCK_GRASS, quarters)] {
            assert!(holds(block), "{block:#x} ({quarters} quarters left) holds no water");
            assert_eq!(floor(block), top, "{block:#x} ({quarters} quarters left)");
            assert_eq!(capacity(block), fluid::SOURCE_DEPTH - top);
            assert_eq!(level(block, 1), top + 1, "an eighth over a floor at {top} stands at {}", level(block, 1));
            // Closed under, open over and on every side above its top.
            assert!(!passes(block, BLOCK_AIR, (0, -1, 0)), "water fell through the floor of {block:#x}");
            assert!(passes(BLOCK_WATER, block, (0, -1, 0)), "water could not fall onto {block:#x}");
            for step in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
                assert!(passes(block, BLOCK_WATER, step) && passes(BLOCK_WATER, block, step));
            }
            assert_eq!(water_in(block, 8), capacity(block), "a floor held more than its cell has room for");
        }
    }
    // A heap of handfuls is the floor dug down three quarters: the same id.
    assert_eq!(floor(dig::heaped(BLOCK_DIRT)), 2);
    // A roof's slab is the half cell its layers say.
    let slab = crate::types::with_layers(crate::types::BLOCK_TILE_SLAB, 4);
    assert_eq!(floor(slab), 4, "{slab:#x}");
    // Not snow, not a whole block, not water, not a log's core.
    assert_eq!(floor(dig::snow_layer(3)), 0, "a layer of snow became a floor for water");
    assert!(!holds(dig::snow_layer(3)));
    for whole in [BLOCK_DIRT, BLOCK_STONE, BLOCK_WATER, BLOCK_AIR, log(Axis::X)] {
        assert_eq!(floor(whole), 0, "{whole:#x}");
    }
    // A block cut from the side is not a floor: the cistern's bite, which the
    // water washes out (`logic::water`), not a cup it fills.
    let side_cut = dig::next_bite(BLOCK_STONE, dig::Side::PosX).unwrap();
    assert!(!holds(side_cut));
}

#[test]
fn a_handful_on_a_heap_in_water_keeps_what_still_fits() {
    let heap = crate::dig::heaped(BLOCK_DIRT);
    let thicker = crate::dig::one_back(heap).unwrap();
    assert_eq!(kept_in(heap, 6, thicker), 4, "a heap thickened by a quarter kept more than its cell holds");
    assert_eq!(kept_in(fluid::with_depth(7), 0, heap), 6, "a heap laid in a pond is not full of the pond");
    assert_eq!(kept_in(BLOCK_AIR, 0, heap), 0);
}
