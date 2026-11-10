//! The churn, as the server settles it: milk poured in, a stroke of the
//! dasher, the butter lifted out and the buttermilk dipped.
//!
//! The rules are `primitive_shared::churn`, decided from the block, the hand
//! and the crouch (`churn::gesture`), so every refusal has a unit test
//! without a socket; what is here is the pack, the world and the news. The
//! strokes are counted in the mortar's table (`logic::mortars`) -- a churn
//! and a mortar are both one arm's rhythm on one cell, and a second table
//! keyed by cell with the same floor would be a copy of the first.

use crate::*;

use primitive_shared::churn::{self, Gesture};
use primitive_shared::notice::Notice;

/// A right click at a churn: see `churn::gesture`.
///
/// **Before the empty-hand guard in `use_block`**, for the mortar's reason:
/// the dasher *is* an empty hand, and so is lifting the butter.
pub(crate) fn use_churn(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
) {
    let (crouching, downed) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.crouching, state.vitals.is_downed())
    };
    // A body on the ground churns nothing: the dasher wants both arms.
    if downed {
        return;
    }
    match churn::gesture(block, held, crouching) {
        Gesture::Nothing => {}
        Gesture::Refused(why) => {
            handle.send(ServerMessage::Notice { what: why });
        }
        Gesture::Pour { churn: next, hand } => {
            // The dairy's own hand-and-cell exchange, cell first and put
            // back if the hand refuses (`work_dairy`), because the churn's
            // vessels are the dairy's: a bowl, a jug of milk.
            work_dairy(ctx, handle, at, block, held, primitive_shared::dairy::Done { barrel: next, hand });
            // Poured out, tipped or dipped: the strokes were for what was in
            // it, and a fresh pouring starts again from none -- unless milk
            // was only added to milk, which is the same churning going on.
            let still_milk = churn::contents(next).is_some_and(|c| c.stage == churn::Stage::Milk);
            if !still_milk {
                ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
            }
        }
        Gesture::Lift { churn: next, pats } => {
            if !ctx.world.replace_block(at.0, at.1, at.2, block, next) {
                return;
            }
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            broadcast_block(ctx, at, next);
            // Into the pack, and what will not fit at the feet: the trap's
            // way with a catch, and the mortar's with a paste.
            land_catch(ctx, handle, churn::BLOCK_BUTTER, pats);
        }
        Gesture::Stroke => stroke(ctx, handle, at, block),
    }
}

/// One stroke of the dasher at the churn at `at`, which holds milk.
fn stroke(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32), block: primitive_shared::types::BlockId) {
    let Some(contents) = churn::contents(block) else {
        return;
    };
    let needed = contents.strokes_needed();
    let Some(done) = ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).stroke(at, Instant::now()) else {
        return; // sooner than an arm swings: see `mortar::STROKE_FLOOR_SECONDS`
    };
    let done = done.min(needed);
    // Everybody near sees the dasher go down and up, the one churning
    // included: their client moves it on this (`ServerMessage::Pounded`,
    // which is a stroke at whatever is worked by strokes).
    let message = ServerMessage::Pounded {
        at,
        done: done.min(u32::from(u8::MAX)) as u8,
        of: needed.min(u32::from(u8::MAX)) as u8,
    };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
    if done < needed {
        return;
    }
    let come = churn::come(block);
    if !ctx.world.replace_block(at.0, at.1, at.2, block, come) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
    broadcast_block(ctx, at, come);
    handle.send(ServerMessage::Notice { what: Notice::ChurnButterCome });
}

/// A churn broken by any path: its strokes are over. The milk in it runs
/// into the ground with the cell -- the row drops the empty churn alone.
pub(crate) fn forget_churn(ctx: &Arc<Context>, broken: primitive_shared::types::BlockId, at: (i32, i32, i32)) {
    if churn::is_churn(broken) {
        ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
    }
}

#[cfg(test)]
#[path = "churning_tests.rs"]
mod churning_tests;
