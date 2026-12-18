//! The butcher's table on the server: the cleaver driven into it and taken
//! back, the table washed with a jug, and the cleaver standing in it worn by
//! the bones it splits. The rules -- what the table is worth, how blood builds
//! and goes, what the cleaver is for -- are `primitive_shared::butchery`, with
//! the argument for each; this is the doing.
//!
//! The cut itself is the carcass's (`butcher_carcass` in the crate root), told
//! that it lies on a table (`animals::Cutting`): the table is a place a cut is
//! made, not a second way of making one.

use std::sync::Arc;
use std::time::Instant;

use primitive_shared::butchery::{blood, has_cleaver, is_cleaver, is_table, washed, with_cleaver};
use primitive_shared::inventory::{Stack, Wear};
use primitive_shared::types::BlockId;

use crate::net::players;
use crate::Context;

/// The slot of the table's store the cleaver stands in.
const CLEAVER_SLOT: usize = 0;

/// `ClientMessage::Cleaver`: the cleaver in hand driven into the table at
/// `at`, or the one standing in it taken back.
///
/// **Which of the two is the table's**, not the client's: a table with a
/// cleaver in it gives it up whatever is in the hand -- the hand reaching
/// for the haft is usually holding the knife it just put down -- and an empty
/// table takes the cleaver in hand or nothing. So the one gesture is both, as
/// a butcher's is.
///
/// **The stack goes into the cell's store and comes out of it whole**: the
/// wear, the edge and the make of the cleaver driven in are the cleaver taken
/// back. The id says only that one stands there (`butchery::CLEAVER_IN`), for
/// the mesher; a cleaver made fresh out of the bit would be a whetstone that
/// cost nothing.
pub(crate) fn cleaver_at_table(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    let (feet, slot, held, dead) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        (state.position, slot, state.inventory.slots().get(slot).copied().flatten(), state.vitals.is_dead())
    };
    if dead {
        return;
    }
    // The use gesture's reach, for the use gesture's reason.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    if !primitive_shared::combat::block_within_reach(
        (feet.0, feet.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), feet.2),
        primitive_shared::geometry::wide(centre),
    ) {
        return;
    }
    let Some(table) = ctx.world.cached_block(at.0, at.1, at.2).filter(|&b| is_table(b)) else {
        return;
    };
    if has_cleaver(table) {
        take_cleaver(ctx, handle, at, table, feet, slot);
        return;
    }
    let Some(held) = held.filter(|stack| is_cleaver(stack.block)) else {
        return;
    };
    // **A claim that keeps strangers off a house keeps a stranger's cleaver
    // out of its table**: the set-down's rule (`set_down_item`), asked as a
    // block put down because the cell's id changes.
    let driven = with_cleaver(table, true);
    if !crate::block_change_allowed(ctx, handle, at, driven) {
        return;
    }
    // Spent, then written, then stored: a cell that refused the write gives
    // the cleaver back, and a store is never filled for a table with no
    // cleaver in it.
    let spent = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let still = state.inventory.slots().get(slot).copied().flatten();
        let same = still.is_some_and(|stack| stack.block == held.block && stack.damage == held.damage);
        let taken = same && state.selected_slot == slot && state.inventory.take_from(slot, 1) == 1;
        if taken {
            state.inventory_dirty = true;
        }
        taken
    };
    if !spent {
        return;
    }
    // **Over the table that was read, or not at all** (`World::replace_block`),
    // for `take_cleaver`'s reason.
    if !ctx.world.replace_block(at.0, at.1, at.2, table, driven) {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.inventory.add_worn(held.block, 1, held.damage);
        state.inventory_dirty = true;
        drop(state);
        crate::send_inventory(handle);
        return;
    }
    // Whatever the store still held is somebody's -- a save from a build that
    // lost the bit, a mod -- and is spilled rather than read as this cleaver.
    let orphan = {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        let orphan = chests.take(at);
        chests.edit(at, |store| store.put_in_slot(CLEAVER_SLOT, Stack::worn(held.block, 1, held.damage)));
        orphan
    };
    if let Some(orphan) = orphan {
        crate::spill_inventory(ctx, &orphan, (centre.0, centre.1 + 0.5, centre.2));
    }
    finish(ctx, handle, at, driven, slot);
}

/// The cleaver standing in `table` back into the hand that reached for it --
/// into the selected square when it is empty, into the pack when it is not,
/// and at the feet when the pack is full: the table has already let go of
/// it, and a refusal that left it standing would be a cleaver that could only
/// be had by breaking the table.
fn take_cleaver(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    table: BlockId,
    feet: (f64, f64, f64),
    slot: usize,
) {
    let pulled = with_cleaver(table, false);
    // **Over the table that was read, or not at all** (`World::replace_block`).
    // An unconditional write here, racing a break of the same table, wrote a
    // table back into the cell the break had just emptied and dropped: one
    // table in the grass and one still standing.
    if !ctx.world.replace_block(at.0, at.1, at.2, table, pulled) {
        return;
    }
    let stored = ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).take(at);
    let spill: Vec<Stack> = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut spill = Vec::new();
        for stack in stored.iter().flat_map(|stored| stored.slots().iter().flatten()) {
            let into_hand = state.inventory.slots().get(slot).is_some_and(|square| square.is_none());
            let left = if into_hand {
                state.inventory.put_in_slot(slot, *stack).map_or(0, |rest| rest.count)
            } else {
                state.inventory.add_worn(stack.block, stack.count, stack.damage)
            };
            if left > 0 {
                spill.push(Stack::worn(stack.block, left, stack.damage));
            }
        }
        state.inventory_dirty = true;
        spill
    };
    if !spill.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for stack in spill {
            items.spawn_worn(stack.block, stack.count, stack.damage, (feet.0, feet.1 + 0.5, feet.2), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }
    finish(ctx, handle, at, pulled, slot);
}

/// What every change of a table's cleaver ends with: the cell told to
/// everybody, the pack to its owner.
fn finish(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32), table: BlockId, slot: usize) {
    ctx.metrics.block_edits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_edit = Some(Instant::now());
        state.gesture.made(primitive_shared::protocol::Action::Place);
    }
    crate::notify_mechanics(ctx, at.0, at.1, at.2);
    crate::broadcast_block(ctx, at, table);
    let left = handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory.block_in(slot);
    crate::held_slot_changed(ctx, handle.id, slot, left);
    crate::send_inventory(handle);
    crate::refresh_carried_weight(handle);
}

/// **A jug of water over a bloodied table washes it clean**, and the jug comes
/// back empty (`butchery::washed`). Answers whether the gesture was the
/// table's: a clean table is not washed -- the jug in hand at one is a drink,
/// and the client does not send this for it.
pub(crate) fn wash_table(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    table: BlockId,
    held: Option<BlockId>,
) -> bool {
    let Some(held) = held else {
        return false;
    };
    let Some(empty) = primitive_shared::types::emptied_vessel(held) else {
        return false;
    };
    if !is_table(table) || blood(table) == 0 {
        return false;
    }
    let clean = washed(table);
    // Over the table that was read (`World::replace_block`): a wash that
    // landed on a table broken a moment before wrote the table back.
    if !ctx.world.replace_block(at.0, at.1, at.2, table, clean) {
        return true;
    }
    if !crate::exchange_in_hand(handle, held, empty) {
        // Only over the clean table this wrote: anything since is somebody
        // else's, and writing the old table over it would be a table made.
        ctx.world.replace_block(at.0, at.1, at.2, clean, table);
        return true;
    }
    ctx.metrics.block_edits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::notify_mechanics(ctx, at.0, at.1, at.2);
    crate::broadcast_block(ctx, at, clean);
    crate::send_inventory(handle);
    crate::refresh_carried_weight(handle);
    true
}

/// **The cleaver standing in the table takes the wear of the cut it made**
/// (`butchery::cleaver_cuts`), as the knife in hand takes its own. Answers the
/// table as it is now: without its cleaver, if that was the last of it -- and
/// the caller writes and tells that, along with the blood.
pub(crate) fn wear_standing_cleaver(ctx: &Arc<Context>, at: (i32, i32, i32), table: BlockId) -> (BlockId, Wear) {
    if !has_cleaver(table) {
        return (table, Wear::None);
    }
    let wear = ctx.chests.lock().unwrap_or_else(|e| e.into_inner()).edit(at, |store| store.wear_tool(CLEAVER_SLOT));
    match wear {
        Wear::Broke => (with_cleaver(table, false), wear),
        _ => (table, wear),
    }
}
