use crate::acts::creatures::butchering_tests::a_hunter;
use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{
    BLOCK_COOKED_MEAT, BLOCK_CORPSE, BLOCK_IRON_INGOT, BLOCK_IRON_PICKAXE, BLOCK_LEATHER_BOOTS,
    BLOCK_LEATHER_TUNIC, BLOCK_REMAINS,
};

/// Where the body ended up, read off the player's own map.
///
/// Not computed from where they were standing: the cell is chosen by
/// `corpse_cell`, which looks for a floor and may go a block up or
/// down, and a test that assumed the feet would be testing the
/// fixture's terrain rather than the code.
fn grave_of(handle: &Arc<players::PlayerHandle>) -> (i32, i32, i32) {
    let state = handle.state.lock().unwrap();
    *state.bags.last().expect("the death left no mark on the map")
}

/// A player carrying the two halves of the bargain -- a soft half
/// that the ground takes and a hard half it cannot -- with a pair of
/// boots on their feet.
fn kitted_out(handle: &Arc<players::PlayerHandle>) {
    let mut state = handle.state.lock().unwrap();
    state.inventory.put_in_slot(0, Stack::new(BLOCK_IRON_PICKAXE, 1));
    state.inventory.put_in_slot(1, Stack::new(BLOCK_IRON_INGOT, 7));
    state.inventory.put_in_slot(2, Stack::new(BLOCK_LEATHER_TUNIC, 1));
    state.inventory.put_in_slot(3, Stack::new(BLOCK_COOKED_MEAT, 4));
    assert!(state.equipment.wear(Stack::new(BLOCK_LEATHER_BOOTS, 1)).is_none());
}

#[test]
fn dying_leaves_your_own_body_holding_everything_you_had_on() {
    let (ctx, handle, _rx) = a_hunter();
    kitted_out(&handle);

    leave_corpse(&ctx, &handle);

    // The body is in the world, at the cell the player is sent back
    // to.
    let at = grave_of(&handle);
    assert_eq!(
        ctx.world.cached_block(at.0, at.1, at.2).map(primitive_shared::types::block_kind),
        Some(BLOCK_CORPSE),
        "there is no body where the player died"
    );
    // ...holding everything, the boots included: armour left on the
    // ghost would make a full set the one thing you cannot lose.
    let inside = ctx.chests.lock().unwrap().contents(at);
    assert_eq!(inside.count(BLOCK_IRON_PICKAXE), 1);
    assert_eq!(inside.count(BLOCK_IRON_INGOT), 7);
    assert_eq!(inside.count(BLOCK_LEATHER_TUNIC), 1);
    assert_eq!(inside.count(BLOCK_COOKED_MEAT), 4);
    assert_eq!(inside.count(BLOCK_LEATHER_BOOTS), 1, "the worn boots stayed on the ghost");
    // ...and the player is carrying none of it, which is the other
    // half of the same rule: a death must not double anybody's stock.
    let state = handle.state.lock().unwrap();
    assert!(state.inventory.is_empty(), "they respawned with their things");
    assert!(state.equipment.is_empty());
    // ...and they are told where it is.
    assert_eq!(state.bags, vec![at], "the way back was not remembered");
}

/// **The whole mechanic, end to end.**
///
/// The body joins the carrion map through `notify_mechanics` -- not
/// through anything the death did on purpose, which is the point:
/// every other way a corpse can appear (a mod, a restart, a chunk
/// coming back) goes through the same queue. Two days of the rot
/// clock later the cell is bones, the leather and the meat are gone
/// with the flesh, and the iron is lying in them.
#[test]
fn a_body_nobody_came_back_for_is_bones_with_the_iron_still_in_it() {
    let (ctx, handle, _rx) = a_hunter();
    kitted_out(&handle);
    leave_corpse(&ctx, &handle);
    let at = grave_of(&handle);

    // The queue, reconciled the way the tick loop reconciles it.
    {
        let mut carrion = ctx.carrion.lock().unwrap();
        carrion.reconcile(64, |cell| ctx.world.cached_block(cell.0, cell.1, cell.2));
        assert_eq!(carrion.len(), 1, "the body never reached the carrion pass");
    }

    // Two days of the clock. Driven through `Rot::pass` rather than
    // through `Carrion::step` directly, because what is being checked
    // is the *seam*: the pass is what rewrites the block and filters
    // the container, and a test that called the parts would have
    // passed while the game did nothing.
    let day = ctx.clock.day_length_seconds();
    // Twice the steps: the meadow's nights are cellar-cool, and a body
    // in cool air ages on every other step (`rot::Keeping::Cool`) as the
    // meat in a pack does. Four days covers any mix of warm and cool.
    let steps_wanted = crate::logic::carrion::CORPSE_STEPS_TO_ROT as f32 * 2.0;
    let seconds = logic::rot::Rot::step_seconds(day) * (steps_wanted + 1.0);
    let mut rot = logic::rot::Rot::new();
    // A second at a time: `due` clamps `dt` to one, so a single huge
    // frame is one step and not a fortnight.
    for _ in 0..(seconds.ceil() as u32) {
        rot.pass(&ctx, 1.0);
    }

    assert_eq!(
        ctx.world.cached_block(at.0, at.1, at.2),
        Some(BLOCK_REMAINS),
        "four days passed and the body is still fresh -- is the spot below freezing?"
    );
    let inside = ctx.chests.lock().unwrap().contents(at);
    // The half a week of ore is still there. This is the promise the
    // mechanic makes to the player who could not get back in time.
    assert_eq!(inside.count(BLOCK_IRON_PICKAXE), 1, "the pick rotted out of the grave");
    assert_eq!(inside.count(BLOCK_IRON_INGOT), 7, "the ingots rotted");
    // ...and the soft half is what hurrying would have bought.
    assert_eq!(inside.count(BLOCK_LEATHER_TUNIC), 0, "the leather outlasted the body");
    assert_eq!(inside.count(BLOCK_LEATHER_BOOTS), 0, "the boots outlasted the body");
    assert_eq!(inside.count(BLOCK_COOKED_MEAT), 0, "two-day-old meat in a corpse");

    // The grave is still on the map: it is still worth walking to,
    // and forgetting it here would strand the player who set out.
    forget_recovered_bags(&ctx, &handle);
    assert_eq!(
        handle.state.lock().unwrap().bags,
        vec![at],
        "the map forgot the grave the moment it rotted"
    );
}
