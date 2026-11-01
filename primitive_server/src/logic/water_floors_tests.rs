//! **Water over a floor part of the way up its cell**: "вода часто
//! застревает и не дотекает". A floor dug down a quarter at a time, a heap of
//! handfuls, the generator's turf lips on every slope and a roof's slab were
//! all walls to the flow, while the mesher drew them full of the water round
//! them -- so a trench dug from a pond stopped at its last cell not dug right
//! through, with the trench's floor visibly under the pond's surface and no
//! water ever coming in. They hold water over their tops now
//! (`held::floor`), levelled by where its surface stands (`held::level`).
//!
//! Every test here reads only what the world says -- the blocks, and the
//! eighths the holder layer keeps (`TestWorld::held_at`) -- so each one also
//! runs, and goes red, against the flow as it was before floors held water.

use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::dig;
use primitive_shared::types::{BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_STONE, BLOCK_WATER};

const TICK: f32 = 1.0 / 20.0;

/// The box every fixture here is built in: stone at y = 0 under all of it,
/// and stone at y = 1 and 2 wherever a fixture has not put something else.
const REACH: i32 = 12;

fn stone_box() -> TestWorld {
    let world = TestWorld::default();
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            world.put(x, 0, z, BLOCK_STONE);
            world.put(x, 1, z, BLOCK_STONE);
            world.put(x, 2, z, BLOCK_AIR);
        }
    }
    world
}

/// The water in a cell, in eighths: its depth if it is water, what it holds
/// beside its block otherwise.
fn water_in(world: &TestWorld, (x, y, z): Cell) -> u8 {
    fluid::depth(world.get(x, y, z)).max(world.held_at(x, y, z))
}

/// **Where a cell's surface stands**, in eighths from its floor, read off the
/// block's own box rather than off `held::level`, so the test does not
/// believe the code it checks: a part block's water stands on its top.
fn surface_of(world: &TestWorld, (x, y, z): Cell) -> u8 {
    let block = world.get(x, y, z);
    let water = water_in(world, (x, y, z));
    if water == 0 {
        return 0;
    }
    let top = dig::part_box(block).map_or(0.0, |(_, max)| max[1]);
    (top * 8.0).round() as u8 + water
}

fn total(world: &TestWorld) -> u32 {
    let mut sum = 0;
    for x in -REACH..=REACH {
        for z in -REACH..=REACH {
            for y in 0..=7 {
                sum += u32::from(water_in(world, (x, y, z)));
            }
        }
    }
    sum
}

/// Runs until nothing is queued, or `limit` steps.
fn settle(sim: &mut Water, world: &TestWorld, limit: usize) {
    for _ in 0..limit {
        if sim.pending() == 0 {
            break;
        }
        sim.step(world, TICK * 3.0, 4096);
    }
}

/// A pond seven eighths deep, `-8..=-2` by `-3..=3` at y = 1, walled in stone.
fn pond(world: &TestWorld, sim: &mut Water) -> Vec<Cell> {
    let mut cells = Vec::new();
    for x in -8..=-2 {
        for z in -3..=3 {
            world.put(x, 1, z, fluid::with_depth(7));
            sim.on_block_changed(x, 1, z);
            cells.push((x, 1, z));
        }
    }
    cells
}

/// One swing of a spade at the top of `cell`, as the server writes it
/// (`net::connection`): the next bite, or -- the last quarter -- the cell
/// gone, leaving the water its floor held (`held::left_behind`).
fn dig_a_quarter(world: &TestWorld, sim: &mut Water, (x, y, z): Cell) {
    let was = world.get(x, y, z);
    let held = world.held_at(x, y, z);
    match dig::next_bite(was, dig::Side::PosY) {
        Some(bitten) => world.put(x, y, z, bitten),
        None => world.put(x, y, z, primitive_shared::held::left_behind(held)),
    }
    sim.on_block_changed(x, y, z);
}

#[test]
fn a_trench_dug_in_quarter_steps_from_a_pond_fills_to_the_ponds_level_with_its_last_cell_part_dug() {
    // The owner's trench, in `world-3`: a pond at seven eighths, a trench of
    // earth dug out of its bank a quarter at a time, and the last cell taken
    // only half way down. Dug the way a player digs it -- a cell at a time,
    // a swing at a time, the water given time to move between swings.
    let world = stone_box();
    let mut sim = Water::new();
    let pond = pond(&world, &mut sim);
    let trench: Vec<Cell> = (-1..=3).map(|x| (x, 1, 0)).collect();
    for &(x, y, z) in &trench {
        world.put(x, y, z, BLOCK_DIRT);
    }
    settle(&mut sim, &world, 2_000);
    let before = total(&world);
    for (i, &cell) in trench.iter().enumerate() {
        let swings = if i + 1 == trench.len() { 2 } else { 4 };
        for _ in 0..swings {
            dig_a_quarter(&world, &mut sim, cell);
            settle(&mut sim, &world, 400);
        }
    }
    settle(&mut sim, &world, 20_000);
    assert_eq!(sim.pending(), 0, "the water never came to rest");
    assert_eq!(total(&world), before, "water was made or lost on the way down the trench");

    let last = *trench.last().unwrap();
    assert!(dig::is_dug(world.get(last.0, last.1, last.2)), "the last cell was dug through: {:#x}", world.get(last.0, last.1, last.2));
    let pond_surface = pond.iter().map(|&c| surface_of(&world, c)).max().unwrap();
    for &cell in &trench {
        let here = surface_of(&world, cell);
        assert!(
            here + 1 >= pond_surface,
            "the trench at {cell:?} stands at {here} eighths beside a pond at {pond_surface}: \
             the water stopped short of it (it holds {})",
            water_in(&world, cell)
        );
    }
}

#[test]
fn a_pond_beside_lips_fills_over_each_to_the_ponds_level_and_then_never_moves_again() {
    // The generator's smooth transitions at a pond's brim: a lip of each
    // height (a quarter, a half, three quarters of turf) standing in the
    // pond's bank, stone behind it.
    let world = stone_box();
    let mut sim = Water::new();
    let pond = pond(&world, &mut sim);
    let lips: Vec<Cell> = [(-1, 1, -2), (-1, 1, 0), (-1, 1, 2)].into();
    for (quarters, &(x, y, z)) in (1..=3).zip(&lips) {
        world.put(x, y, z, dig::lowered(BLOCK_GRASS, quarters));
        sim.on_block_changed(x, y, z);
    }
    let before = total(&world);
    settle(&mut sim, &world, 20_000);
    assert_eq!(sim.pending(), 0, "the pond and its lips never came to rest");
    assert_eq!(total(&world), before, "water was made or lost over the lips");
    let pond_surface = pond.iter().map(|&c| surface_of(&world, c)).max().unwrap();
    for &lip in &lips {
        let here = surface_of(&world, lip);
        assert!(
            water_in(&world, lip) > 0 && here + 1 >= pond_surface,
            "the lip at {lip:?} ({:#x}) stands at {here} eighths beside a pond at {pond_surface}",
            world.get(lip.0, lip.1, lip.2)
        );
        assert!(
            dig::is_turf_lip(world.get(lip.0, lip.1, lip.2)),
            "the water took the lip at {lip:?} away: {:#x}",
            world.get(lip.0, lip.1, lip.2)
        );
    }
    // **At rest is at rest**: woken again, every cell of it, it moves
    // nothing -- no eighth handed back and forth across a lip for ever.
    let lips_held: Vec<u8> = lips.iter().map(|&c| water_in(&world, c)).collect();
    for x in -9..=0 {
        for z in -4..=4 {
            sim.on_block_changed(x, 1, z);
        }
    }
    let mut written = 0;
    for _ in 0..2_000 {
        written += sim.step(&world, TICK * 3.0, 4096).len();
    }
    assert_eq!(written, 0, "the water at rest beside the lips was written {written} times");
    assert_eq!(lips.iter().map(|&c| water_in(&world, c)).collect::<Vec<_>>(), lips_held, "the lips' water churned");
    assert_eq!(total(&world), before);
}

#[test]
fn the_first_quarter_off_a_cell_at_a_ponds_edge_lets_the_pond_over_it() {
    // A pond at seven eighths, and the earth beside it dug one quarter: its
    // top is at six, an eighth under the pond's surface. Levelling cannot
    // split a difference of one, and this is the very cell a digger opens
    // first -- so the first eighth over a sill goes on its own rule
    // (`Water::over_the_sill`), and stays there.
    let world = stone_box();
    let mut sim = Water::new();
    pond(&world, &mut sim);
    world.put(-1, 1, 0, BLOCK_DIRT);
    settle(&mut sim, &world, 2_000);
    dig_a_quarter(&world, &mut sim, (-1, 1, 0));
    settle(&mut sim, &world, 20_000);
    assert_eq!(sim.pending(), 0, "an eighth over a sill never came to rest");
    assert_eq!(water_in(&world, (-1, 1, 0)), 1, "the pond did not come over the first quarter dug off its bank");
}

#[test]
fn water_poured_over_a_lip_falls_into_it_rather_than_standing_on_its_top_a_cell_up() {
    // "Вода над четвертным переходом висит": water in the cell over a lip a
    // quarter high stood on that cell's floor -- three quarters of a block
    // above the turf it was running over. It falls into the lip's cell, to
    // the top of it, and only what does not fit stays a cell up.
    let world = stone_box();
    let mut sim = Water::new();
    let lip = dig::lowered(BLOCK_GRASS, 1);
    world.put(0, 1, 0, lip);
    for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        world.put(x, 2, z, BLOCK_STONE);
    }
    world.put(0, 2, 0, BLOCK_WATER);
    sim.on_block_changed(0, 2, 0);
    settle(&mut sim, &world, 2_000);
    assert_eq!(water_in(&world, (0, 1, 0)), 6, "the lip's cell did not fill to its top");
    assert_eq!(fluid::depth(world.get(0, 2, 0)), 2, "the rest is not standing over the lip");
    // Its blades are under water now: the lip is mown, and still a lip.
    assert_eq!(primitive_shared::garden::regrown(world.get(0, 1, 0)), lip);
}

#[test]
fn water_over_a_terrace_of_lips_and_a_stone_strip_beside_it_comes_to_one_level() {
    // The scenario's well (`waterflow_tests`): nine quarter lips and a strip
    // of bare stone floor along one side, four cells of water let in over
    // the middle lip. At rest the surface over the lips and over the stone is
    // one surface, to within an eighth.
    let world = stone_box();
    let mut sim = Water::new();
    let lip = dig::lowered(BLOCK_GRASS, 1);
    for x in 0..=3 {
        for z in 0..=2 {
            world.put(x, 1, z, if x < 3 { lip } else { BLOCK_AIR });
            for y in 2..=6 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    for y in 2..=5 {
        world.put(1, y, 1, BLOCK_WATER);
        sim.on_block_changed(1, y, 1);
    }
    let before = total(&world);
    settle(&mut sim, &world, 20_000);
    assert_eq!(sim.pending(), 0);
    assert_eq!(total(&world), before);
    let levels: Vec<u8> = (0..=3).flat_map(|x| (0..=2).map(move |z| (x, 1, z))).map(|c| surface_of(&world, c)).collect();
    let (low, high) = (*levels.iter().min().unwrap(), *levels.iter().max().unwrap());
    assert!(high <= low + 1, "the water over the lips and the stone rests at {levels:?}");
}

#[test]
fn a_heap_holding_water_carried_off_by_a_stream_leaves_the_water() {
    // The other end of the heap's bargain (`wash_out`): running water takes
    // the earth downstream, and the water the heap held stays where it was.
    let world = stone_box();
    let mut sim = Water::new();
    for x in -3..=8 {
        world.put(x, 1, 0, BLOCK_AIR);
    }
    let heap = dig::heaped(BLOCK_DIRT);
    world.put(3, 1, 0, heap);
    world.set_held(3, 1, 0, 3);
    for x in -3..=-1 {
        world.put(x, 1, 0, BLOCK_WATER);
        sim.on_block_changed(x, 1, 0);
    }
    let before = total(&world);
    settle(&mut sim, &world, 20_000);
    assert_eq!(total(&world), before, "a heap carried off took its water with it");
}
