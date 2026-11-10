use crate::acts::creatures::butchering_tests::{a_hunter, hold, FLOOR};
use super::*;
use primitive_shared::churn::{contents, Stage, BLOCK_BOWL_BUTTERMILK, BLOCK_BUTTER, BLOCK_CHURN, STROKES_A_MEASURE};
use primitive_shared::inventory::Stack;
use primitive_shared::types::{BLOCK_AIR, BLOCK_BOWL, BLOCK_BOWL_MILK, BLOCK_STONE};

/// A stride from where the hunter stands, on a stone floor.
const TUB: (i32, i32, i32) = (0, FLOOR + 1, 1);

fn a_churn(ctx: &Arc<Context>) {
    assert!(ctx.world.set_block(TUB.0, TUB.1 - 1, TUB.2, BLOCK_STONE));
    assert!(ctx.world.set_block(TUB.0, TUB.1, TUB.2, BLOCK_CHURN));
}

fn tub(ctx: &Arc<Context>) -> primitive_shared::types::BlockId {
    ctx.world.cached_block(TUB.0, TUB.1, TUB.2).unwrap_or(BLOCK_AIR)
}

#[test]
fn two_bowls_of_milk_are_churned_into_a_pat_of_butter_and_two_bowls_of_buttermilk() {
    // **The whole churning through the server**: the milk leaves the bowls
    // and is in the block, the strokes are counted against the churn's
    // clock, the last brings the butter, an empty hand lifts it and the
    // bowls dip what is left.
    let (ctx, handle, _rx) = a_hunter();
    a_churn(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_BOWL_MILK, 2)));
    use_block(&ctx, &handle, TUB);
    // The first bowl came back empty and is in the hand now; the second is
    // in the pack. Hold it again.
    hold(&handle, Some(Stack::new(BLOCK_BOWL_MILK, 1)));
    use_block(&ctx, &handle, TUB);
    assert_eq!(contents(tub(&ctx)).map(|c| c.measures), Some(2), "two bowls went in");

    hold(&handle, None);
    let needed = STROKES_A_MEASURE * 2;
    for stroke in 0..needed {
        use_block(&ctx, &handle, TUB);
        let mut strokes = ctx.mortars.lock().unwrap();
        if stroke + 1 < needed {
            assert_eq!(strokes.done(TUB), stroke + 1, "stroke {stroke} did not count");
        }
        strokes.let_the_arm_swing(TUB);
    }
    assert_eq!(contents(tub(&ctx)).map(|c| c.stage), Some(Stage::Come), "{needed} strokes did not bring the butter");

    use_block(&ctx, &handle, TUB);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_BUTTER), 1, "the butter was not lifted out");
    assert_eq!(contents(tub(&ctx)).map(|c| c.stage), Some(Stage::Buttermilk));

    // Two bowls in the hand's square, which the butter went into first.
    hold(&handle, None);
    hold(&handle, Some(Stack::new(BLOCK_BOWL, 2)));
    for n in 1..=2 {
        use_block(&ctx, &handle, TUB);
        assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_BOWL_BUTTERMILK), n, "bowl {n} did not dip");
    }
    assert_eq!(tub(&ctx), BLOCK_CHURN, "the last bowl did not empty the churn");
}

#[test]
fn a_stroke_every_frame_churns_no_faster_than_an_arm() {
    let (ctx, handle, _rx) = a_hunter();
    a_churn(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_BOWL_MILK, 1)));
    use_block(&ctx, &handle, TUB);
    hold(&handle, None);
    for _ in 0..20 {
        use_block(&ctx, &handle, TUB);
    }
    assert_eq!(ctx.mortars.lock().unwrap().done(TUB), 1, "twenty strokes in one instant counted as more than one");
    assert_eq!(contents(tub(&ctx)).map(|c| c.stage), Some(Stage::Milk));
}
