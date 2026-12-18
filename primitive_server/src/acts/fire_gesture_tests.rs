use crate::acts::creatures::butchering_tests::{a_hunter, hold, FLOOR};
use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{
    BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_FLINT, BLOCK_TORCH, BLOCK_TORCH_LIT,
};

/// On the floor, a stride from where the hunter stands.
const FIRE: (i32, i32, i32) = (0, FLOOR + 1, 1);

#[test]
fn a_torch_held_to_a_burning_campfire_comes_away_lit() {
    let (ctx, handle, _rx) = a_hunter();
    assert!(ctx.world.set_block(FIRE.0, FIRE.1, FIRE.2, BLOCK_CAMPFIRE_LIT));
    hold(&handle, Some(Stack::new(BLOCK_TORCH, 3)));

    use_block(&ctx, &handle, FIRE);

    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count(BLOCK_TORCH_LIT), 1, "the torch did not light at a burning fire");
    assert_eq!(state.inventory.count(BLOCK_TORCH), 2, "more than one torch was taken from the pile");
    drop(state);
    assert_eq!(
        ctx.world.cached_block(FIRE.0, FIRE.1, FIRE.2),
        Some(BLOCK_CAMPFIRE_LIT),
        "lighting a torch put the fire out"
    );
}

#[test]
fn a_torch_at_a_cold_campfire_stays_unlit() {
    let (ctx, handle, _rx) = a_hunter();
    assert!(ctx.world.set_block(FIRE.0, FIRE.1, FIRE.2, BLOCK_CAMPFIRE));
    hold(&handle, Some(Stack::new(BLOCK_TORCH, 1)));
    use_block(&ctx, &handle, FIRE);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_TORCH_LIT), 0);
}

#[test]
fn striking_a_campfire_spends_one_nodule_and_a_refused_strike_spends_none() {
    let (ctx, handle, _rx) = a_hunter();
    assert!(ctx.world.set_block(FIRE.0, FIRE.1, FIRE.2, BLOCK_CAMPFIRE));
    hold(&handle, Some(Stack::new(BLOCK_FLINT, 3)));

    use_block(&ctx, &handle, FIRE);
    // By kind: a fire just struck is a small one (`campfire::Flame::Kindling`).
    assert_eq!(ctx.world.cached_block(FIRE.0, FIRE.1, FIRE.2).map(primitive_shared::types::block_kind), Some(BLOCK_CAMPFIRE_LIT), "the fire did not catch");
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_FLINT), 2, "the strike that lit it kept the flint");

    // The same strike at the fire now burning lights nothing, and so
    // costs nothing.
    use_block(&ctx, &handle, FIRE);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_FLINT), 2, "a strike at a lit fire spent flint");
}

#[test]
fn a_knife_peels_bark_off_a_birch_and_a_willow_and_resin_off_the_rest() {
    use primitive_shared::types::{
        BLOCK_BIRCH_BARK, BLOCK_BIRCH_LOG, BLOCK_FLINT_KNIFE, BLOCK_RESIN, BLOCK_WILLOW_BARK, BLOCK_WILLOW_LOG,
    };
    for (trunk, yields) in [(BLOCK_BIRCH_LOG, BLOCK_BIRCH_BARK), (BLOCK_WILLOW_LOG, BLOCK_WILLOW_BARK)] {
        let (ctx, handle, _rx) = a_hunter();
        assert!(ctx.world.set_block(FIRE.0, FIRE.1, FIRE.2, trunk));
        hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
        use_block(&ctx, &handle, FIRE);
        let pack = &handle.state.lock().unwrap().inventory;
        assert_eq!(pack.count(yields), 1, "the trunk gave no bark");
        assert_eq!(pack.count(BLOCK_RESIN), 0, "a hardwood bled resin");
    }
}

#[test]
fn a_knife_scores_a_standing_trunk_for_resin_once_until_it_heals() {
    use primitive_shared::types::{oriented, Axis, BLOCK_FLINT_KNIFE, BLOCK_LOG, BLOCK_RESIN};
    let (ctx, handle, _rx) = a_hunter();
    assert!(ctx.world.set_block(FIRE.0, FIRE.1, FIRE.2, BLOCK_LOG));
    hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    use_block(&ctx, &handle, FIRE);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_RESIN), 1, "a scored trunk gave no resin");
    assert_eq!(ctx.world.cached_block(FIRE.0, FIRE.1, FIRE.2), Some(BLOCK_LOG), "tapping changed the trunk");
    use_block(&ctx, &handle, FIRE);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_RESIN), 1, "the same wound bled twice");
    // A log lying on the ground is deadfall, not a trunk that bleeds.
    let lying = (FIRE.0, FIRE.1 + 1, FIRE.2);
    assert!(ctx.world.set_block(lying.0, lying.1, lying.2, oriented(BLOCK_LOG, Axis::X)));
    use_block(&ctx, &handle, lying);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_RESIN), 1, "deadfall gave resin");
}

#[test]
fn resin_relights_a_burnt_out_standing_torch_from_either_cell() {
    use primitive_shared::types::{BLOCK_RESIN, BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH_OUT};
    let (ctx, handle, _rx) = a_hunter();
    let top = (FIRE.0, FIRE.1 + 1, FIRE.2);
    assert!(ctx.world.set_block(FIRE.0, FIRE.1, FIRE.2, BLOCK_STANDING_TORCH));
    assert!(ctx.world.set_block(top.0, top.1, top.2, BLOCK_STANDING_TORCH_OUT));
    hold(&handle, Some(Stack::new(BLOCK_RESIN, 2)));
    use_block(&ctx, &handle, FIRE);
    assert_eq!(ctx.world.cached_block(top.0, top.1, top.2), Some(BLOCK_STANDING_TORCH_LIT), "resin at the pole did not light the top");
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_RESIN), 1);
    use_block(&ctx, &handle, top);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_RESIN), 1, "a burning torch took more resin");
}

#[test]
fn ash_dug_into_a_furrow_dresses_it_once() {
    use primitive_shared::types::{BLOCK_ASH, BLOCK_FARMLAND};
    let (ctx, handle, _rx) = a_hunter();
    assert!(ctx.world.set_block(FIRE.0, FIRE.1, FIRE.2, BLOCK_FARMLAND));
    hold(&handle, Some(Stack::new(BLOCK_ASH, 2)));
    use_block(&ctx, &handle, FIRE);
    let field = ctx.world.cached_block(FIRE.0, FIRE.1, FIRE.2).unwrap();
    assert!(primitive_shared::wildfire::is_dressed(field), "the ash did not go into the furrow");
    use_block(&ctx, &handle, FIRE);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_ASH), 1, "a dressed furrow took ash again");
}

#[test]
fn dung_cleared_off_a_tired_furrow_is_dug_into_it() {
    use primitive_shared::types::{BLOCK_FARMLAND, BLOCK_STONE};
    use primitive_shared::wildfire::{after_harvest, is_dressed, is_tired};
    // A pat can land on a furrow at all: `leave_dung` wants ground that
    // holds a roof under the cell it drops into.
    assert!(primitive_shared::types::blocks_the_sky(after_harvest(BLOCK_FARMLAND).unwrap()));
    let (ctx, _handle, _rx) = a_hunter();
    let furrow = (FIRE.0, FIRE.1 - 1, FIRE.2);
    assert!(ctx.world.set_block(furrow.0, furrow.1, furrow.2, after_harvest(BLOCK_FARMLAND).unwrap()));
    manure_the_furrow_under(&ctx, FIRE);
    let field = ctx.world.cached_block(furrow.0, furrow.1, furrow.2).unwrap();
    assert!(is_dressed(field) && !is_tired(field), "the muck did not go into the furrow");
    // ...and on anything that is not a furrow it does nothing.
    assert!(ctx.world.set_block(furrow.0, furrow.1, furrow.2, BLOCK_STONE));
    manure_the_furrow_under(&ctx, FIRE);
    assert_eq!(ctx.world.cached_block(furrow.0, furrow.1, furrow.2), Some(BLOCK_STONE));
}

/// "floating patches of ash … not affected by gravity" (itch, 1.5.1): ash
/// lying on a bush that burnt to nothing stayed in the air, because the
/// fire was the one edit that never asked what its cells held up.
#[test]
fn ash_on_a_bush_that_burns_away_does_not_stay_in_the_air() {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_ASH, BLOCK_BURNING_LEAVES};
    let (ctx, handle, _rx) = a_hunter();
    let bush = (4, FLOOR + 3, 4);
    // The fire burns only where somebody is to see it.
    let near = [(handle.id, (3.5, (FLOOR + 1) as f32, 3.5))];
    let over = (bush.0, bush.1 + 1, bush.2);
    assert!(ctx.world.set_block(bush.0, bush.1, bush.2, BLOCK_BURNING_LEAVES));
    assert!(ctx.world.set_block(over.0, over.1, over.2, BLOCK_ASH));
    ctx.wildfire.lock().unwrap().on_block_changed(bush.0, bush.1, bush.2);
    for _ in 0..20 * 120 {
        step_wildfire(&ctx, &near, 0.05);
        if ctx.world.cached_block(bush.0, bush.1, bush.2) == Some(BLOCK_AIR) {
            break;
        }
    }
    assert_eq!(ctx.world.cached_block(bush.0, bush.1, bush.2), Some(BLOCK_AIR), "the bush never burnt through");
    assert_eq!(ctx.world.cached_block(over.0, over.1, over.2), Some(BLOCK_AIR), "the ash is still hanging where the bush was");
}
