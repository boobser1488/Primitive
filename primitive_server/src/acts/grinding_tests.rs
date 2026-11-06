use crate::acts::creatures::butchering_tests::{a_hunter, hold, FLOOR};
use super::*;
use primitive_shared::dye::{dye_of, Dye};
use primitive_shared::inventory::Stack;
use primitive_shared::mortar::{contents, BLOCK_DYE_BLUE, BLOCK_MORTAR_BOWL, GRINDS};
use primitive_shared::types::{BLOCK_AIR, BLOCK_CORNFLOWER, BLOCK_STONE, BLOCK_WOOL_TUNIC};

/// A stride from where the hunter stands, on a stone floor.
const BOWL: (i32, i32, i32) = (0, FLOOR + 1, 1);

fn a_mortar(ctx: &Arc<Context>) {
    assert!(ctx.world.set_block(BOWL.0, BOWL.1 - 1, BOWL.2, BLOCK_STONE));
    assert!(ctx.world.set_block(BOWL.0, BOWL.1, BOWL.2, BLOCK_MORTAR_BOWL));
}

fn bowl(ctx: &Arc<Context>) -> primitive_shared::types::BlockId {
    ctx.world.cached_block(BOWL.0, BOWL.1, BOWL.2).unwrap_or(BLOCK_AIR)
}

#[test]
fn two_cornflowers_go_in_are_pounded_and_come_out_as_two_blue_pastes() {
    // **The whole bowl through the server**: the handfuls leave the hand and
    // are in the block, the strokes are counted against the bowl's clock,
    // the last turns it to paste, and an empty hand takes the paste home.
    let (ctx, handle, _rx) = a_hunter();
    a_mortar(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_CORNFLOWER, 3)));
    use_block(&ctx, &handle, BOWL);
    use_block(&ctx, &handle, BOWL);
    assert_eq!(contents(bowl(&ctx)).map(|c| c.count), Some(2));
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_CORNFLOWER), 1, "two left the hand");

    hold(&handle, None);
    let needed = GRINDS[4].strokes * 2;
    for stroke in 0..needed {
        use_block(&ctx, &handle, BOWL);
        // The arm's rhythm, on the bowl's own clock: a stroke sooner than
        // the floor would not count.
        let mut mortars = ctx.mortars.lock().unwrap();
        if stroke + 1 < needed {
            assert_eq!(mortars.done(BOWL), stroke + 1, "stroke {stroke} did not count");
        }
        mortars.let_the_arm_swing(BOWL);
    }
    assert_eq!(contents(bowl(&ctx)).map(|c| c.ground), Some(true), "{needed} strokes did not make paste");

    use_block(&ctx, &handle, BOWL);
    assert_eq!(bowl(&ctx), BLOCK_MORTAR_BOWL, "the paste stayed in the bowl");
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_DYE_BLUE), 2);
}

#[test]
fn a_stroke_every_frame_pounds_no_faster_than_an_arm() {
    let (ctx, handle, _rx) = a_hunter();
    a_mortar(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_CORNFLOWER, 1)));
    use_block(&ctx, &handle, BOWL);
    hold(&handle, None);
    for _ in 0..20 {
        use_block(&ctx, &handle, BOWL);
    }
    assert_eq!(ctx.mortars.lock().unwrap().done(BOWL), 1, "twenty clicks in a breath were twenty strokes");
    assert_eq!(contents(bowl(&ctx)).map(|c| c.ground), Some(false));
}

#[test]
fn a_broken_mortar_gives_back_the_mortar_and_what_was_in_it() {
    let (ctx, handle, _rx) = a_hunter();
    a_mortar(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_CORNFLOWER, 3)));
    for _ in 0..3 {
        use_block(&ctx, &handle, BOWL);
    }
    let broken = bowl(&ctx);
    let before = ctx.items.lock().unwrap().len();
    drop_block_items(&ctx, broken, BOWL);
    assert!(ctx.items.lock().unwrap().len() >= before + 2, "the mortar and the flowers both drop");
}

#[test]
fn a_blue_paste_dropped_on_a_wool_tunic_dyes_it_and_two_are_spent() {
    let (ctx, handle, _rx) = a_hunter();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(3, Stack::new(BLOCK_WOOL_TUNIC, 1));
        state.inventory.put_in_slot(4, Stack::new(BLOCK_DYE_BLUE, 3));
    }
    dye_garment(&ctx, &handle, 4, 3);
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.block_in(3).and_then(dye_of), Some(Dye::Blue));
    assert_eq!(state.inventory.count_in(4), 1);
}

#[test]
fn one_paste_is_not_enough_for_a_tunic_and_nothing_is_spent() {
    let (ctx, handle, _rx) = a_hunter();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(3, Stack::new(BLOCK_WOOL_TUNIC, 1));
        state.inventory.put_in_slot(4, Stack::new(BLOCK_DYE_BLUE, 1));
    }
    dye_garment(&ctx, &handle, 4, 3);
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.block_in(3), Some(BLOCK_WOOL_TUNIC));
    assert_eq!(state.inventory.count_in(4), 1);
}
