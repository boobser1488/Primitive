//! **Water and the walls round it**: "у воды с физикой проблемы, наливается в
//! углы через стены". A wall of whole blocks is a wall on every one of its
//! faces, and two blocks that meet at an edge leave no gap along it: what is
//! diagonally across the joint is reached round the ends of the wall or over
//! it, or not at all.

use super::*;
use crate::logic::falling::tests::TestWorld;
use crate::logic::rng::Rng;
use primitive_shared::held;
use primitive_shared::hollow;
use primitive_shared::types::{Axis, BLOCK_AIR, BLOCK_LOG, BLOCK_PLANKS, BLOCK_STONE, BLOCK_WATER};
use std::collections::{HashSet, VecDeque};

const TICK: f32 = 1.0 / 20.0;

/// How far the fixtures reach: the box the water is shut in, and the stone
/// round it.
const BOX: i32 = 5;
const TOP: i32 = 5;

/// A box of stone: a floor at y = 0 and a rim a cell outside `BOX` all the
/// way up, so nothing that happens inside can leave the fixture.
fn walled_box() -> TestWorld {
    let world = TestWorld::default();
    for x in -BOX - 1..=BOX + 1 {
        for z in -BOX - 1..=BOX + 1 {
            world.put(x, 0, z, BLOCK_STONE);
            if x.abs() > BOX || z.abs() > BOX {
                for y in 1..=TOP + 1 {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
        }
    }
    world
}

fn cells() -> impl Iterator<Item = Cell> {
    (1..=TOP).flat_map(|y| (-BOX..=BOX).flat_map(move |x| (-BOX..=BOX).map(move |z| (x, y, z))))
}

/// Every cell water could ever reach from where it is now: the cells joined
/// to a wet one face to face through cells water can be in. **A face, not an
/// edge** -- this is the whole statement of the rule under test.
///
/// A hollow log is a cell water can be in through its two ends only
/// (`held::passes`), so its bark is a face that is shut.
fn reachable(world: &TestWorld) -> HashSet<Cell> {
    let mut seen: HashSet<Cell> = cells().filter(|&c| water_in(world, c) > 0).collect();
    let mut queue: VecDeque<Cell> = seen.iter().copied().collect();
    while let Some((x, y, z)) = queue.pop_front() {
        let from = world.get(x, y, z);
        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0), (0, -1, 0)] {
            let next = (x + dx, y + dy, z + dz);
            let to = world.get(next.0, next.1, next.2);
            let open = Water::holds_water(to) || held::holds(to);
            if open && held::passes(from, to, (dx, dy, dz)) && cells().any(|c| c == next) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    seen
}

/// The eighths in a cell: its depth, or what a holder holds beside its block.
fn water_in(world: &TestWorld, (x, y, z): Cell) -> u8 {
    held::water_in(world.get(x, y, z), world.held_at(x, y, z))
}

fn total(world: &TestWorld) -> u32 {
    cells().map(|c| u32::from(water_in(world, c))).sum()
}

/// Runs the flow until it rests, checking after **every step** that no water
/// stands anywhere `allowed` does not hold: a leak that a later step levelled
/// away again is still a leak a player saw.
fn run_and_watch(sim: &mut Water, world: &TestWorld, allowed: &HashSet<Cell>, steps: usize, what: &str) {
    for step in 0..steps {
        if sim.pending() == 0 {
            return;
        }
        sim.step(world, TICK * 3.0, 4096);
        for (x, y, z) in cells() {
            let depth = water_in(world, (x, y, z));
            assert!(
                depth == 0 || allowed.contains(&(x, y, z)),
                "{what}: at step {step} ({x}, {y}, {z}) holds {depth} eighths, and no face-to-face path of open cells joins it to any water",
            );
        }
    }
}

/// The owner's picture, in every way it can be turned: a pool on one side of
/// a wall of whole blocks laid on the diagonal -- a staircase of blocks each
/// touching the next only along an edge -- and the dry side behind it. Every
/// cell of the pool's edge has a dry cell diagonally across a joint, which is
/// exactly the corner "через стыки" the owner saw fill. The pool at the foot
/// of the wall, a cell up on ground, and two and three deep.
#[test]
fn a_pool_against_a_wall_of_whole_blocks_never_reaches_across_a_joint_into_the_corner_behind() {
    for wall in [BLOCK_STONE, BLOCK_PLANKS] {
        for (sx, sz) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            for (floor, depth) in [(1, 1), (2, 1), (1, 2), (1, 3)] {
                let world = walled_box();
                let side = |x: i32, z: i32| sx * x + sz * z;
                for (x, y, z) in cells() {
                    let block = if y < floor || side(x, z) == 1 {
                        wall
                    } else if side(x, z) <= 0 && y < floor + depth {
                        BLOCK_WATER
                    } else {
                        BLOCK_AIR
                    };
                    world.put(x, y, z, block);
                }
                // The corner diagonally across the joint of (sx, 0) and
                // (0, sz) from the pool's cell at the origin.
                let corner = (sx, floor, sz);
                let allowed = reachable(&world);
                assert!(
                    !allowed.contains(&corner),
                    "the fixture is wrong: the corner {corner:?} is joined to the pool face to face"
                );
                let before = total(&world);
                let mut sim = Water::new();
                for cell in cells() {
                    sim.on_block_changed(cell.0, cell.1, cell.2);
                }
                let what = format!(
                    "{} wall facing ({sx}, {sz}), pool floor {floor}, {depth} deep",
                    primitive_shared::types::block_name(wall)
                );
                run_and_watch(&mut sim, &world, &allowed, 2_000, &what);
                assert_eq!(sim.pending(), 0, "{what}: the pool never came to rest");
                assert_eq!(total(&world), before, "{what}: water was made or lost");
                assert_eq!(fluid::depth(world.get(corner.0, corner.1, corner.2)), 0, "{what}: the corner filled");
            }
        }
    }
}
/// **The property, over random walls**: in a box of random whole blocks,
/// hollow logs lying either way and random water, no water ever stands in a
/// cell that is not joined face to face, through faces water can cross, to
/// where water was at the start. Every step is checked, not only the end.
#[test]
fn water_never_crosses_an_edge_where_two_whole_blocks_meet_in_random_walls() {
    let mut rng = Rng::seeded(0x00c0_ffee);
    for seed in 0..60 {
        let world = walled_box();
        for (x, y, z) in cells() {
            let roll = rng.below(100);
            let block = if roll < 32 {
                if rng.chance(0.5) { BLOCK_STONE } else { BLOCK_PLANKS }
            } else if roll < 40 {
                let axis = if rng.chance(0.5) { Axis::X } else { Axis::Z };
                hollow::hollow_log(BLOCK_LOG, axis).expect("an oak hollow log")
            } else if roll < 56 {
                fluid::with_depth(1 + rng.below(8) as u8)
            } else {
                BLOCK_AIR
            };
            world.put(x, y, z, block);
            if held::holds(block) && rng.chance(0.5) {
                world.set_held(x, y, z, 1 + rng.below(8) as u8);
            }
        }
        let allowed = reachable(&world);
        let before = total(&world);
        let mut sim = Water::new();
        for cell in cells() {
            sim.on_block_changed(cell.0, cell.1, cell.2);
        }
        let what = format!("random walls #{seed}");
        run_and_watch(&mut sim, &world, &allowed, 3_000, &what);
        assert_eq!(total(&world), before, "{what}: water was made or lost");
    }
}

/// **A hollow log's flank is a wall to the body search too**, not only to
/// the neighbour rules: a log full of water lying across a sealed pool's
/// edge, its one open end let out into a dry channel. The log empties down
/// the channel and the pool along its flank -- touching it only through the
/// bark -- keeps every eighth it had.
#[test]
fn a_hollow_log_emptying_through_its_end_draws_nothing_through_its_flank() {
    let world = walled_box();
    for (x, y, z) in cells() {
        world.put(x, y, z, if y == 1 { BLOCK_STONE } else { BLOCK_AIR });
    }
    // The log, along x, its -x end against stone and its +x end open onto
    // a channel four long.
    let log = hollow::hollow_log(BLOCK_LOG, Axis::X).expect("an oak hollow log");
    world.put(0, 1, 0, log);
    world.set_held(0, 1, 0, fluid::SOURCE_DEPTH);
    for x in 1..=4 {
        world.put(x, 1, 0, BLOCK_AIR);
    }
    // The pool along its +z flank: three cells, full, stone on every other
    // side of them.
    for x in -2..=0 {
        world.put(x, 1, 1, BLOCK_WATER);
    }
    let pool = |world: &TestWorld| -> u32 { (-2..=0).map(|x| u32::from(fluid::depth(world.get(x, 1, 1)))).sum() };
    let before = pool(&world);
    let mut sim = Water::new();
    for cell in cells() {
        sim.on_block_changed(cell.0, cell.1, cell.2);
    }
    for _ in 0..2_000 {
        if sim.pending() == 0 {
            break;
        }
        sim.step(&world, TICK * 3.0, 4096);
    }
    assert!(world.held_at(0, 1, 0) < fluid::SOURCE_DEPTH, "the log never emptied down its channel");
    assert_eq!(pool(&world), before, "the log drew water out of the pool through its flank");
}
