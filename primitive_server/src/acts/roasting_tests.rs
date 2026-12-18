use crate::acts::creatures::butchering_tests::{a_hunter, hold, FLOOR};
use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::spit::{facing, piece, BLOCK_SPIT, PIECES};
use primitive_shared::types::{BLOCK_AIR, BLOCK_CAMPFIRE_LIT, BLOCK_COOKED_MEAT, BLOCK_RAW_MEAT, BLOCK_STONE};

/// A stride from where the hunter stands: a lit fire on a stone floor, and
/// the spit over it.
const SPIT: (i32, i32, i32) = (0, FLOOR + 2, 1);

fn a_spit_over_a_fire(ctx: &Arc<Context>) {
    assert!(ctx.world.set_block(SPIT.0, SPIT.1 - 2, SPIT.2, BLOCK_STONE));
    assert!(ctx.world.set_block(SPIT.0, SPIT.1 - 1, SPIT.2, BLOCK_CAMPFIRE_LIT));
    assert!(ctx.world.set_block(SPIT.0, SPIT.1, SPIT.2, BLOCK_SPIT));
}

fn spit_now(ctx: &Arc<Context>) -> BlockId {
    ctx.world.cached_block(SPIT.0, SPIT.1, SPIT.2).unwrap_or(BLOCK_AIR)
}

#[test]
fn a_haunch_turned_steadily_over_a_lit_fire_comes_off_finer_than_the_embers_make_it() {
    let (ctx, handle, _rx) = a_hunter();
    a_spit_over_a_fire(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_RAW_MEAT, 1)));
    use_block(&ctx, &handle, SPIT);
    assert_eq!(piece(spit_now(&ctx)), Some(0), "the haunch did not go on");
    hold(&handle, None);
    // A quarter turn every four seconds of a steady fire, the server's tick
    // by hand, until every side is past done.
    let done = PIECES[0].done;
    let mut seconds = 0.0;
    while seconds < done * 6.0 {
        for _ in 0..80 {
            step_spits(&ctx, 0.05);
        }
        seconds += 4.0;
        let before = facing(spit_now(&ctx));
        use_block(&ctx, &handle, SPIT);
        ctx.mortars.lock().unwrap().let_the_arm_swing(SPIT);
        assert_eq!(facing(spit_now(&ctx)), (before + 1) % 4, "the spit did not turn");
        let sides = ctx.spits.lock().unwrap().sides(SPIT);
        if sides.iter().all(|&h| h >= done) {
            break;
        }
    }
    handle.state.lock().unwrap().crouching = true;
    use_block(&ctx, &handle, SPIT);
    assert_eq!(spit_now(&ctx), BLOCK_SPIT, "the piece stayed on the spit");
    let state = handle.state.lock().unwrap();
    let slot = (0..primitive_shared::inventory::SLOTS)
        .find(|&s| state.inventory.block_in(s) == Some(BLOCK_COOKED_MEAT))
        .expect("no roast in the pack");
    let quality = state.inventory.slots()[slot].unwrap().quality();
    assert!(quality.byte() >= primitive_shared::spit::DONE_QUALITY, "an evenly turned haunch came off at {}", quality.byte());
}

#[test]
fn a_turn_every_frame_turns_the_spit_no_faster_than_an_arm() {
    let (ctx, handle, _rx) = a_hunter();
    a_spit_over_a_fire(&ctx);
    hold(&handle, Some(Stack::new(BLOCK_RAW_MEAT, 1)));
    use_block(&ctx, &handle, SPIT);
    hold(&handle, None);
    for _ in 0..20 {
        use_block(&ctx, &handle, SPIT);
    }
    assert_eq!(facing(spit_now(&ctx)), 1, "twenty turns in one instant turned it more than a quarter");
}

/// The bug this pins: a steak a day from rotting, put on the spit and taken
/// straight off with a crouch, came off as a fresh steak.
#[test]
fn a_stale_steak_put_on_the_spit_and_taken_off_raw_is_as_old_as_it_went_on() {
    use primitive_shared::food::{rot_stage, with_rot_stage};
    let (ctx, handle, _rx) = a_hunter();
    a_spit_over_a_fire(&ctx);
    let stale = with_rot_stage(BLOCK_RAW_MEAT, 5);
    hold(&handle, Some(Stack::new(stale, 1)));
    use_block(&ctx, &handle, SPIT);
    assert_eq!(piece(spit_now(&ctx)), Some(0), "the steak did not go on");
    hold(&handle, None);
    handle.state.lock().unwrap().crouching = true;
    use_block(&ctx, &handle, SPIT);
    assert_eq!(spit_now(&ctx), BLOCK_SPIT, "the steak stayed on the spit");
    let state = handle.state.lock().unwrap();
    let back = (0..primitive_shared::inventory::SLOTS)
        .filter_map(|s| state.inventory.block_in(s))
        .find(|&b| primitive_shared::types::block_kind(b) == BLOCK_RAW_MEAT)
        .expect("no steak in the pack");
    assert_eq!(rot_stage(back), 5, "the spit made a stale steak fresh");
}

#[test]
fn a_spit_is_refused_anywhere_but_over_a_fire() {
    let (ctx, handle, _rx) = a_hunter();
    assert!(ctx.world.set_block(3, FLOOR, 3, BLOCK_STONE));
    assert!(spit_wants_fire(&ctx, &handle, BLOCK_SPIT, (3, FLOOR + 1, 3)));
    assert!(ctx.world.set_block(3, FLOOR + 1, 3, BLOCK_CAMPFIRE_LIT));
    assert!(!spit_wants_fire(&ctx, &handle, BLOCK_SPIT, (3, FLOOR + 2, 3)));
}
