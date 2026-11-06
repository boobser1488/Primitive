//! The mortar and the dyes, as the server settles them: a handful in, a
//! stroke of the pestle, the paste out, and a paste worked into a garment.
//!
//! The rules are `primitive_shared::mortar` and `dye`; what is here is the
//! pack, the world and the news. What a use at a bowl does is decided there,
//! from the block, the hand and the crouch (`mortar::gesture`), so every
//! refusal has a unit test without a socket.

use crate::*;

use primitive_shared::mortar::{self, Gesture};
use primitive_shared::notice::Notice;

/// A right click at a mortar: see `mortar::gesture`.
///
/// **Before the empty-hand guard in `use_block`**, because the stroke *is*
/// an empty hand -- the hand is on the pestle -- and so is taking the paste
/// out.
pub(crate) fn use_mortar(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
) {
    let (crouching, downed, slot) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.crouching, state.vitals.is_downed(), state.selected_slot)
    };
    // A body on the ground pounds nothing: the pestle wants an arm and a
    // back over the bowl.
    if downed {
        return;
    }
    match mortar::gesture(block, held, crouching) {
        Gesture::Nothing => {}
        Gesture::Refused(why) => {
            handle.send(ServerMessage::Notice { what: why });
        }
        Gesture::Put(now) => {
            // Over the block that was read, or two hands at one bowl put the
            // fifth handful in after the fourth.
            if !ctx.world.replace_block(at.0, at.1, at.2, block, now) {
                return;
            }
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            broadcast_block(ctx, at, now);
            let left = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                state.inventory.take_from(slot, 1);
                state.inventory_dirty = true;
                state.inventory.block_in(slot)
            };
            held_slot_changed(ctx, handle.id, slot, left);
            send_inventory(handle);
            refresh_carried_weight(handle);
        }
        Gesture::Take { block: what, count } => {
            if !ctx.world.replace_block(at.0, at.1, at.2, block, mortar::BLOCK_MORTAR_BOWL) {
                return;
            }
            ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
            ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
            broadcast_block(ctx, at, mortar::BLOCK_MORTAR_BOWL);
            // Into the pack, and what will not fit at the feet: the trap's
            // way with a catch.
            land_catch(ctx, handle, what, count);
        }
        Gesture::Stroke => stroke(ctx, handle, at, block),
    }
}

/// One stroke of the pestle at the bowl at `at`, which holds raw handfuls.
fn stroke(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32), block: primitive_shared::types::BlockId) {
    let Some(contents) = mortar::contents(block) else {
        return;
    };
    let needed = contents.strokes_needed();
    let Some(done) = ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).stroke(at, Instant::now()) else {
        return; // sooner than an arm swings: see `STROKE_FLOOR_SECONDS`
    };
    let done = done.min(needed);
    // Everybody who can see the bowl sees the pestle go round, the one
    // pounding included: their client moves it on this, not on the click
    // (`ServerMessage::Pounded`).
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
    let paste = mortar::ground_up(block);
    if !ctx.world.replace_block(at.0, at.1, at.2, block, paste) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
    broadcast_block(ctx, at, paste);
    handle.send(ServerMessage::Notice { what: Notice::MortarGround });
}

/// A mortar broken by any path: its handfuls, raw or pounded, beside the
/// empty mortar its row drops. Called from `drop_block_items`, which every
/// way a cell turns into items goes through.
pub(crate) fn spill_mortar(ctx: &Arc<Context>, broken: primitive_shared::types::BlockId, at: (i32, i32, i32)) {
    let Some((block, count)) = mortar::spilled(broken) else {
        return;
    };
    ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn_kept(
        block,
        count,
        0,
        primitive_shared::geometry::wide(centre),
        (0.0, 0.0, 0.0),
        Instant::now(),
    );
}

/// `ClientMessage::Dye`: the paste in `paste` worked into the garment in
/// `garment`, as many pastes as it soaks up (`dye::apply`).
///
/// Refused in silence where the client would not have offered it -- a paste
/// that is not a dye, a garment that takes none, the colour it already is --
/// and said where it would: too few pastes in the stack.
pub(crate) fn dye_garment(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, paste: usize, garment: usize) {
    let dyed = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || paste == garment {
            return;
        }
        let (Some(dye), Some(cloth)) = (state.inventory.block_in(paste), state.inventory.block_in(garment)) else {
            return;
        };
        let Some((coloured, pastes)) = primitive_shared::dye::apply(cloth, dye) else {
            return;
        };
        if state.inventory.count_in(paste) < pastes {
            drop(state);
            handle.send(ServerMessage::Notice { what: Notice::NotCarryingEnough });
            return;
        }
        state.inventory.take_from(paste, pastes);
        state.inventory.retype_slot(garment, coloured);
        state.inventory_dirty = true;
        (state.selected_slot, state.inventory.block_in(state.selected_slot), coloured)
    };
    let (selected, in_hand, _) = dyed;
    held_slot_changed(ctx, handle.id, selected, in_hand);
    send_inventory(handle);
    refresh_carried_weight(handle);
}

#[cfg(test)]
#[path = "grinding_tests.rs"]
mod grinding_tests;
