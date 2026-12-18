//! The spit, as the server settles it: a piece put on, a quarter turn of
//! it, the fire under it roasting the side down, and the piece taken off as
//! well or as badly as it was turned.
//!
//! The rules are `primitive_shared::spit` -- the gesture, the shares of the
//! heat, what a piece comes off as -- so every one of them has a unit test
//! without a socket; what is here is the pack, the world, the clock and the
//! news. The heat each side has had is `logic::spits`'s; the turns are
//! counted against the mortar's floor (`logic::mortars`), because a spit is
//! turned by the same arm at the same rhythm a pestle is.

use crate::*;

use primitive_shared::notice::Notice;
use primitive_shared::spit::{self, Gesture};
use primitive_shared::types::BlockId;

/// A right click at a spit: see `spit::gesture`.
///
/// **Before the empty-hand guard in `use_block`**, for the mortar's reason:
/// the turning *is* an empty hand, and so is taking the piece off.
pub(crate) fn use_spit(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: BlockId,
    held: Option<BlockId>,
) {
    let (crouching, downed, slot) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.crouching, state.vitals.is_downed(), state.selected_slot)
    };
    if downed {
        return;
    }
    match spit::gesture(block, held, crouching) {
        Gesture::Nothing => {}
        Gesture::Refused(why) => {
            handle.send(ServerMessage::Notice { what: why });
        }
        Gesture::Put(now) => {
            // Over the block that was read, or two hands at one spit put
            // two pieces on it.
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
            let stage = held.map_or(0, primitive_shared::food::rot_stage);
            ctx.spits.lock().unwrap_or_else(|e| e.into_inner()).put(at, stage);
            if let Some(piece) = spit::piece(now) {
                tell(ctx, at, piece, &[0.0; 4]);
            }
        }
        Gesture::Turn => turn(ctx, at, block),
        Gesture::Take => take_off(ctx, handle, at, block),
    }
}

/// A quarter turn of the spit at `at`, if the arm could have made it.
fn turn(ctx: &Arc<Context>, at: (i32, i32, i32), block: BlockId) {
    // The floor under the rhythm (`mortar::STROKE_FLOOR_SECONDS`): a client
    // that sent a turn every frame would otherwise spin the spit like a
    // wheel and roast every side at once.
    if ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).stroke(at, Instant::now()).is_none() {
        return;
    }
    let next = spit::turned(block);
    if !ctx.world.replace_block(at.0, at.1, at.2, block, next) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    broadcast_block(ctx, at, next);
    let sides = {
        let mut spits = ctx.spits.lock().unwrap_or_else(|e| e.into_inner());
        spits.start(at);
        spits.sides(at)
    };
    if let Some(piece) = spit::piece(next) {
        tell(ctx, at, piece, &sides);
    }
}

/// The piece off the spit at `at` and into the pack, as roasted as its
/// sides say (`spit::roasted`).
fn take_off(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32), block: BlockId) {
    if spit::piece(block).is_none() {
        return;
    }
    if !ctx.world.replace_block(at.0, at.1, at.2, block, spit::BLOCK_SPIT) {
        return;
    }
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    broadcast_block(ctx, at, spit::BLOCK_SPIT);
    let (sides, stage) = forget_roast(ctx, at);
    let Some((item, quality)) = spit::off_the_spit(block, &sides, stage) else { return };
    let damage = u32::from(quality.byte()) << primitive_shared::quality::QUALITY_SHIFT;
    let (spare, feet) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let spare = state.inventory.add_worn(item, 1, damage);
        state.inventory_dirty = true;
        (spare, state.position)
    };
    if spare > 0 {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn_kept(
            item,
            spare,
            damage,
            (feet.0, feet.1 + 0.5, feet.2),
            (0.0, 0.0, 0.0),
            Instant::now(),
        );
    }
    send_inventory(handle);
    refresh_carried_weight(handle);
}

/// **Every spit a tick on**: the side down takes the fire's heat and the
/// others their shares (`spit::roast`), and whoever is near is told once a
/// second (`logic::spits::TOLD_EVERY_SECONDS`).
///
/// A spit whose cell is no longer a loaded spit -- broken, emptied by a
/// path that did not come through here -- is let go. A spit over a fire
/// that is out roasts nothing, and keeps what it had.
pub(crate) fn step_spits(ctx: &Arc<Context>, dt: f32) {
    let cells = ctx.spits.lock().unwrap_or_else(|e| e.into_inner()).cells();
    for at in cells {
        let block = ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(primitive_shared::types::BLOCK_AIR);
        let Some(piece) = spit::piece(block) else {
            ctx.spits.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
            continue;
        };
        let under = ctx.world.cached_block(at.0, at.1 - 1, at.2).unwrap_or(primitive_shared::types::BLOCK_AIR);
        let heat = spit::heat_of(under);
        if heat <= 0.0 {
            continue;
        }
        let (due, sides) = {
            let mut spits = ctx.spits.lock().unwrap_or_else(|e| e.into_inner());
            let due = spits.roast(at, spit::facing(block), heat, dt);
            (due, spits.sides(at))
        };
        if due {
            tell(ctx, at, piece, &sides);
        }
    }
}

/// Tells everybody who has the chunk how far each side of the piece at
/// `at` is roasted (`ServerMessage::Roasting`).
fn tell(ctx: &Arc<Context>, at: (i32, i32, i32), piece: usize, sides: &primitive_shared::spit::Sides) {
    let message = ServerMessage::Roasting { at, sides: logic::spits::told(piece, sides) };
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(message.clone());
    }
}

/// A spit broken by any path: the piece on it beside the bare spit its row
/// drops, as roasted as it was. Called from `drop_block_items`.
pub(crate) fn spill_spit(ctx: &Arc<Context>, broken: BlockId, at: (i32, i32, i32)) {
    if !spit::is_spit(broken) {
        return;
    }
    let (sides, stage) = forget_roast(ctx, at);
    let Some((item, quality)) = spit::off_the_spit(broken, &sides, stage) else { return };
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn_kept(
        item,
        1,
        u32::from(quality.byte()) << primitive_shared::quality::QUALITY_SHIFT,
        primitive_shared::geometry::wide(centre),
        (0.0, 0.0, 0.0),
        Instant::now(),
    );
}

/// The spit at `at` out of both tables: the heat its sides had and how old
/// the piece was when it went on, if that was seen.
fn forget_roast(ctx: &Arc<Context>, at: (i32, i32, i32)) -> (primitive_shared::spit::Sides, Option<u8>) {
    let mut spits = ctx.spits.lock().unwrap_or_else(|e| e.into_inner());
    let stage = spits.stage(at);
    let sides = spits.forget(at).unwrap_or([0.0; 4]);
    drop(spits);
    ctx.mortars.lock().unwrap_or_else(|e| e.into_inner()).forget(at);
    (sides, stage)
}

/// Refused before the item is spent: a spit set up anywhere but over a
/// fire, said rather than the generic "needs solid ground", because the
/// ground under a spit is not what it wants.
pub(crate) fn spit_wants_fire(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, block: BlockId, at: (i32, i32, i32)) -> bool {
    if !spit::is_spit(block) {
        return false;
    }
    let under = ctx.world.cached_block(at.0, at.1 - 1, at.2).unwrap_or(primitive_shared::types::BLOCK_AIR);
    if spit::stands_over(under) {
        return false;
    }
    handle.send(ServerMessage::Notice { what: Notice::SpitWantsFire });
    true
}

#[cfg(test)]
#[path = "roasting_tests.rs"]
mod roasting_tests;
