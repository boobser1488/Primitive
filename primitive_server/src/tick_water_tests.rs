//! **The water and the falling sand meet in the tick** (`step_cells`): what
//! one moves, the other has to hear about, or the water stands beside a cell
//! the sand has left as if the sand were still there.

use super::*;
use primitive_shared::fluid;
use primitive_shared::types::{BlockId, BLOCK_AIR, BLOCK_SAND, BLOCK_STONE, BLOCK_WATER};

const TICK: f32 = 1.0 / 20.0;

/// A loaded world with nothing in the air over chunk (0, 0) but what a test
/// puts there, high above the generated ground.
fn a_world() -> Arc<Context> {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    for x in -1..=1 {
        for z in -1..=1 {
            let chunk = ctx.world.generate(ChunkPos { x, z });
            ctx.world.insert(chunk);
        }
    }
    ctx
}

/// What a player's break does to the cells that watch: the sand hears of
/// the hole, and so does every mechanic (`acts::breaking`).
fn dig_out(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    assert!(ctx.world.set_block(at.0, at.1, at.2, BLOCK_AIR));
    ctx.falling.lock().unwrap().on_block_changed(at.0, at.1, at.2);
    notify_mechanics(ctx, at.0, at.1, at.2);
}

fn put(ctx: &Arc<Context>, at: (i32, i32, i32), block: BlockId) {
    assert!(ctx.world.set_block(at.0, at.1, at.2, block));
}

#[test]
fn a_pool_held_by_a_bank_of_sand_runs_into_the_cell_the_sand_slid_out_of() {
    // A pool two deep on a thick stone floor, its east bank a column of sand
    // five high standing on stone, and the player digs the foot of the sand
    // out from below the pool's floor -- a cell no water touches, and none
    // of whose neighbours holds any. The sand above slides down a cell, and
    // the top of the bank is open beside a full cell of the pool.
    //
    //   y 202   #  W W W  [s]  #      [s] = the cell the sand leaves
    //   y 201   #  W W W   s   #
    //   y 200   #  # # #   s   #
    //   y 199   #  # # #   s   #
    //   y 198   #  # # #  (s)  #      (s) = the foot, dug out
    //   y 197   #  # # #   #   #
    //          x=0 1 2 3   4   5
    const Y: i32 = 198;
    let ctx = a_world();
    for x in 0..=5 {
        for z in 0..=4 {
            put(&ctx, (x, Y - 1, z), BLOCK_STONE);
            for y in Y..=Y + 5 {
                let wall = x == 0 || x == 5 || z == 0 || z == 4;
                let block = if wall && y <= Y + 4 {
                    BLOCK_STONE
                } else if x == 4 && y <= Y + 4 {
                    BLOCK_SAND
                } else if y <= Y + 2 {
                    BLOCK_STONE
                } else if y <= Y + 4 {
                    BLOCK_WATER
                } else {
                    BLOCK_AIR
                };
                put(&ctx, (x, y, z), block);
            }
        }
    }
    let left = (4, Y + 4, 2);
    let beside = (3, Y + 4, 2);

    dig_out(&ctx, (4, Y, 2));
    // Ten seconds: the sand is down in a fraction of one, and the water
    // moves a cell every flow step.
    for tick in 0..200u64 {
        step_cells(&ctx, tick, TICK);
    }

    assert_eq!(
        ctx.world.cached_block(4, Y, 2),
        Some(BLOCK_SAND),
        "the fixture is wrong: the sand never slid into the foot that was dug out"
    );
    let there = ctx.world.cached_block(left.0, left.1, left.2).unwrap();
    let pool = ctx.world.cached_block(beside.0, beside.1, beside.2).unwrap();
    assert!(
        fluid::depth(there) > 0,
        "the pool stood full beside the cell the sand slid out of and never ran into it: \
         {there:#x} there, {} eighths beside it",
        fluid::depth(pool)
    );
}
