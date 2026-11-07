use crate::acts::creatures::butchering_tests::{a_hunter, hold, FLOOR};
use super::*;
use primitive_shared::grindstone::{water, with_water, BLOCK_GRINDSTONE, TROUGH_FULL, TURNS_A_STEP};
use primitive_shared::inventory::Stack;
use primitive_shared::tools::{blunt_step, is_hardened, steeled, with_edge, BLUNTEST};
use primitive_shared::types::{BLOCK_AIR, BLOCK_BRONZE_AXE, BLOCK_IRON_AXE, BLOCK_JUG, BLOCK_JUG_WATER, BLOCK_STONE};

/// A stride from where the hunter stands, on a stone floor.
const STONE: (i32, i32, i32) = (0, FLOOR + 1, 1);

fn a_grindstone(ctx: &Arc<Context>) {
    assert!(ctx.world.set_block(STONE.0, STONE.1 - 1, STONE.2, BLOCK_STONE));
    assert!(ctx.world.set_block(STONE.0, STONE.1, STONE.2, BLOCK_GRINDSTONE));
}

fn stone_now(ctx: &Arc<Context>) -> BlockId {
    ctx.world.cached_block(STONE.0, STONE.1, STONE.2).unwrap_or(BLOCK_AIR)
}

fn in_hand(handle: &Arc<players::PlayerHandle>) -> Stack {
    let state = handle.state.lock().unwrap();
    state.inventory.slots()[state.selected_slot].expect("nothing in the hand")
}

/// `n` turns of the crank, at the arm's rhythm on the stone's own clock.
fn turn_n(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, n: u32) {
    for _ in 0..n {
        use_block(ctx, handle, STONE);
        ctx.mortars.lock().unwrap().let_the_arm_swing(STONE);
    }
}

#[test]
fn a_jug_fills_the_trough_and_a_blunt_bronze_axe_is_ground_sharp_at_a_wet_stone() {
    let (ctx, handle, _rx) = a_hunter();
    a_grindstone(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_JUG_WATER, 1)));
    use_block(&ctx, &handle, STONE);
    assert_eq!(water(stone_now(&ctx)), TROUGH_FULL, "the jug did not fill the trough");
    assert_eq!(in_hand(&handle).block, BLOCK_JUG, "the jug did not come back empty");

    hold(&handle, None);
    hold(&handle, Some(Stack::worn(with_edge(BLOCK_BRONZE_AXE, BLUNTEST), 1, 245)));
    turn_n(&ctx, &handle, TURNS_A_STEP * u32::from(BLUNTEST));
    assert_eq!(blunt_step(in_hand(&handle).block), 0, "nine turns left the axe blunt");
    assert!(water(stone_now(&ctx)) < TROUGH_FULL, "the stone drank nothing");
}

#[test]
fn a_steeled_axe_ground_on_a_dry_stone_loses_its_temper() {
    let (ctx, handle, _rx) = a_hunter();
    a_grindstone(&ctx);
    hold(&handle, Some(Stack::worn(with_edge(steeled(BLOCK_IRON_AXE), BLUNTEST), 1, 215)));
    turn_n(&ctx, &handle, TURNS_A_STEP * u32::from(BLUNTEST));
    let axe = in_hand(&handle);
    assert!(!is_hardened(axe.block), "a dry stone left the steel hard");
    assert_eq!(blunt_step(axe.block), 0, "it was not ground");
    assert_eq!(stone_now(&ctx), with_water(0));
}
