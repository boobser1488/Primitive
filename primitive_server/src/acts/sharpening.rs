//! The grindstone, as the server settles it: water into the trough, and a
//! turn of the crank with an edge held to the stone.
//!
//! The rules are `primitive_shared::grindstone` -- the gesture, and what one
//! turn does to the tool, the trough and the temper (`grindstone::turn`) --
//! so every one of them has a unit test without a socket. What is here is
//! the pack, the world and the news. The turns are counted in the mortar's
//! table by cell (`logic::mortars`), against the same floor; the dry turns
//! of a run beside them (`Context::dry_turns`).

use crate::*;

use primitive_shared::grindstone::{self, Gesture};
use primitive_shared::types::BlockId;

/// A right click at a grindstone: see `grindstone::gesture`.
pub(crate) fn use_grindstone(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: BlockId,
    held: Option<BlockId>,
) {
    let downed = handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.is_downed();
    if downed {
        return;
    }
    match grindstone::gesture(block, held) {
        Gesture::Nothing => {}
        Gesture::Refused(why) => {
            handle.send(ServerMessage::Notice { what: why });
        }
        Gesture::Fill(now) => {
            // The dairy's exchange: the cell first, put back if the hand
            // refuses (`work_dairy`), the jug becoming the empty jug.
            let Some(held) = held else { return };
            if !ctx.world.replace_block(at.0, at.1, at.2, block, now) {
                return;
            }
            if !exchange_in_hand(handle, held, grindstone::EMPTIED_JUG) {
                ctx.world.replace_block(at.0, at.1, at.2, now, block);
                return;
            }
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            broadcast_block(ctx, at, now);
            send_inventory(handle);
            refresh_carried_weight(handle);
            ctx.dry_turns.lock().unwrap_or_else(|e| e.into_inner()).remove(&at);
        }
        Gesture::Turn => turn(ctx, handle, at, block),
    }
}

/// One turn of the crank at the stone at `at`, the tool in the hand held to
/// it.
fn turn(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32), block: BlockId) {
    let Some(turns) = ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).stroke(at, Instant::now()) else {
        return; // sooner than an arm turns a crank: `mortar::STROKE_FLOOR_SECONDS`
    };
    let water = grindstone::water(block);
    let dry = {
        let mut dry = ctx.dry_turns.lock().unwrap_or_else(|e| e.into_inner());
        if water == 0 {
            let n = dry.entry(at).or_insert(0);
            *n += 1;
            *n
        } else {
            dry.remove(&at);
            0
        }
    };
    // Everybody near sees the wheel go round and the sparks fly: the turn,
    // in the message every stroke-worked thing is told in
    // (`ServerMessage::Pounded`). Nought of nought: a stone is never done,
    // and how wet it is is its block (`grindstone::water`).
    let message = ServerMessage::Pounded { at, done: 0, of: 0 };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
    let turned = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let Some(tool) = state.inventory.slots().get(slot).copied().flatten() else { return };
        if !primitive_shared::tools::takes_an_edge(tool.block) || state.vitals.is_dead() {
            return;
        }
        let turned = grindstone::turn(tool, water, turns, dry);
        if turned.tool != tool {
            // Taken out and put back: `put_in_slot` hands back a stack whose
            // word differs from the one in the square (`Stack::stacks_with`).
            state.inventory.take_slot(slot);
            state.inventory.put_in_slot(slot, turned.tool);
            state.inventory_dirty = true;
        }
        (turned, slot, turned.tool != tool)
    };
    let (turned, slot, changed) = turned;
    if changed {
        held_slot_changed(ctx, handle.id, slot, Some(turned.tool.block));
        send_inventory(handle);
    }
    if turned.water != water {
        let now = grindstone::with_water(turned.water);
        if ctx.world.replace_block(at.0, at.1, at.2, block, now) {
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            broadcast_block(ctx, at, now);
        }
    }
    if let Some(said) = turned.said {
        handle.send(ServerMessage::Notice { what: said });
    }
}

/// A grindstone broken by any path: its turns are over.
pub(crate) fn forget_grindstone(ctx: &Arc<Context>, broken: BlockId, at: (i32, i32, i32)) {
    if grindstone::is_grindstone(broken) {
        ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
        ctx.dry_turns.lock().unwrap_or_else(|e| e.into_inner()).remove(&at);
    }
}

#[cfg(test)]
#[path = "sharpening_tests.rs"]
mod sharpening_tests;
