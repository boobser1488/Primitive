//! What follows a block changing: the cells that lose their support and
//! come down, a quake and a drought, a tree felled and anyone under it, the
//! drops a broken block leaves, the water a broken vessel tips out, and
//! the broadcasts -- and the re-sends of cells a client is still owed --
//! that tell everyone who can see the cell.
//!
//! One module because they are one chain. Breaking a cell can drop an
//! item, unsettle the tuft on top of it and wake a mechanism beside it,
//! and each of those is a change that has to be told; split across files,
//! the order they happen in, and the lock order they keep, stop being
//! readable.

use crate::*;
use primitive_shared::wrap::Row;

/// **Everything a client is owed, sent again.** Once a tick, for every
/// player whose queue has room: what a full queue refused (`net::owed`), and
/// the pack and the clothes whose flags `send_inventory` and `send_equipment`
/// left up. This is what makes a refusal a delay rather than a loss.
///
/// **In the order a client needs them**: the cells first, because a pack
/// that arrives ahead of the block it was spent on is a pack drawn against
/// the wrong world; then where the body is; then the pack and the clothes;
/// then every kept state, in `owed::Slot`'s order.
///
/// Rejected: **sending the pack every few seconds whatever happened.** It
/// would heal the same loss, a few seconds late, and cost a whole pack on
/// the wire for every player every few seconds forever to cover a loss that
/// happens to one of them when their link is full. Rejected too: **a
/// reliable second queue for state.** Every message in the one queue keeps
/// its order with the rest -- a pack arriving ahead of the block update that
/// spent from it is a pack drawn against the wrong world for a frame -- and
/// two queues would have to be ordered against each other by hand.
pub(crate) fn resend_owed(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>]) {
    for handle in handles {
        // Not into a queue that is still full: the try would only be
        // refused again and counted against the player as one more drop
        // (`slow_client_drop_threshold`), and a client that is behind
        // would be pushed toward the kick by the very thing that is
        // trying to help it.
        if handle.room() == 0 {
            continue;
        }
        if handle.owes() {
            resend_owed_cells(ctx, handle);
            resend_owed_correction(handle);
        }
        send_inventory(handle);
        send_equipment(handle);
        if handle.owes_kept() {
            let (at_station, loaded) = {
                let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                (state.station.is_some(), state.loaded_chunks.clone())
            };
            handle.resend_kept(|slot| match (slot, slot.cell()) {
                (crate::net::owed::Slot::Station, _) => at_station,
                (_, Some(cell)) => loaded.contains(&ChunkPos::from_global(cell.0, cell.2).0),
                _ => true,
            });
        }
    }
}

/// **The cells a client missed, as the world has them now** -- not as the
/// lost messages had them, which may be two changes old. Only for chunks the
/// client still holds: one it let go of comes back whole when it is asked
/// for again.
pub(crate) fn resend_owed_cells(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let cells = handle.take_owed_cells();
    if cells.is_empty() {
        return;
    }
    let loaded = handle.state.lock().unwrap_or_else(|e| e.into_inner()).loaded_chunks.clone();
    let changes: Vec<BlockChange> = cells
        .into_iter()
        .filter(|&(x, _, z)| loaded.contains(&ChunkPos::from_global(x, z).0))
        .filter_map(|(x, y, z)| {
            let block_id = ctx.world.cached_block(x, y, z)?;
            Some(BlockChange { global_x: x, global_y: y, global_z: z, block_id })
        })
        .collect();
    // ...and the water the holders among them hold (`held`), behind the
    // blocks that say they are holders: a patch a chunk, every level as the
    // world has it now.
    let mut held: std::collections::HashMap<ChunkPos, Vec<(u32, u8)>> = std::collections::HashMap::new();
    for change in changes.iter().filter(|c| primitive_shared::held::holds(c.block_id)) {
        let (x, y, z) = (change.global_x, change.global_y, change.global_z);
        let (pos, lx, lz) = ChunkPos::from_global(x, z);
        let level = ctx.world.held_water(x, y, z).unwrap_or(0);
        held.entry(pos).or_default().push((primitive_shared::types::Chunk::index(lx, y as usize, lz) as u32, level));
    }
    send_owed_cells(handle, &changes);
    for (chunk, cells) in held {
        if !handle.send(ServerMessage::HeldWater { chunk, cells, whole: false }) {
            break;
        }
    }
}

/// The owed cells in batches, stopping at the first the queue refuses.
///
/// **What was not tried is owed again.** A refusal of a batch is noted by
/// the send itself, cell by cell -- but the batches after it were taken out
/// of the ledger with the rest and never sent, and they used to be dropped
/// there: a queue with room for one batch of a long backlog sent that one
/// and lost the others, and the blocks on that player's screen stayed what
/// they were. Not sent into the full queue either: every refusal is counted
/// against the player (`slow_client_drop_threshold`).
pub(crate) fn send_owed_cells(handle: &Arc<players::PlayerHandle>, changes: &[BlockChange]) {
    let mut batches = changes.chunks(OWED_CELLS_A_MESSAGE);
    for batch in batches.by_ref() {
        if !handle.send(ServerMessage::BlockUpdates(batch.to_vec())) {
            break;
        }
    }
    let rest: Vec<BlockChange> = batches.flatten().copied().collect();
    if !rest.is_empty() {
        handle.owe_again(ServerMessage::BlockUpdates(rest));
    }
}

/// How many cells one message sent again carries: a few tens of kilobytes,
/// so that a storm of falling sand owed to a client is a handful of messages
/// and not one that holds its writer up.
pub(crate) const OWED_CELLS_A_MESSAGE: usize = 2048;

/// **A correction the client never heard, as where the server has the body
/// now.** Not the place the lost one named: the anticheat may have allowed
/// the player on from it since, and putting them back there would be a
/// second correction for nothing.
pub(crate) fn resend_owed_correction(handle: &Arc<players::PlayerHandle>) {
    let Some(reason) = handle.take_owed_correction() else {
        return;
    };
    let at = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let at = state.position;
        // `teleport`'s two, for its reasons: the anticheat judges from here,
        // and a correction is not a fall.
        state.anticheat.reset_to(at);
        state.vitals.clear_fall();
        at
    };
    handle.send(ServerMessage::PositionCorrection { x: at.0, y: at.1, z: at.2, reason });
}

/// Pulls down anything that was standing on a cell which has just
/// stopped being able to hold it, and says what changed.
///
/// Worldgen refuses to *plant* grass on rock or a cactus on soil (see
/// `types::can_grow_on`), but nothing enforced that afterwards: mine the
/// dirt out from under a tuft and it stayed exactly where it was,
/// hanging in the air with daylight under it. The same went for a sand
/// column collapsing beneath a cactus, which is the commonest way it
/// happened, since sand is the one thing that falls.
///
/// Cascading matters as much as the first step. A cactus is a stack, and
/// removing the sand under it has to take the whole plant, not the
/// bottom segment -- so each cell that is emptied becomes the new ground
/// for the one above it, which is then asked the same question.
///
/// Returns the changes rather than broadcasting them, because the two
/// callers have different ideas about batching: a player's edit sends
/// one message per cell, the falling-block simulation groups a tick's
/// worth by chunk.
pub(crate) fn collapse_unsupported(
    ctx: &Arc<Context>,
    x: i32,
    y: i32,
    z: i32,
) -> Vec<BlockChange> {
    use primitive_shared::types::{BLOCK_AIR, CHUNK_SIZE_Y};

    let mut broken = Vec::new();
    let Some(ground) = ctx.world.cached_block(x, y, z) else {
        return broken; // the chunk is not loaded; nothing to decide
    };

    // The run of plants standing on this cell, read before anything is
    // changed. Stops at the first thing that is not one, which is
    // usually the very first cell.
    let mut column = Vec::new();
    for level in (y + 1)..CHUNK_SIZE_Y as i32 {
        match ctx.world.cached_block(x, level, z) {
            Some(block) if primitive_shared::types::needs_support(block) => {
                column.push(block)
            }
            _ => break,
        }
    }

    for (offset, block) in column
        .iter()
        .copied()
        .take(unsupported_run(ground, &column))
        .enumerate()
    {
        let level = y + 1 + offset as i32;
        // **Only what is still there.** The column was read before anything
        // changed, and the partner of a half taken below -- a door's top, a
        // standing torch's flame -- has already gone with it
        // (`break_bed_partner`): writing air over that air paid the thing out
        // a second time, so a door whose floor was dug out dropped two doors.
        //
        // ...and only what is still there *at the write* (`World::replace_block`):
        // two breaks under one plant in the same instant each read it, each
        // found it unsupported, and each dropped it.
        if ctx.world.cached_block(x, level, z) != Some(block) {
            continue;
        }
        if !ctx.world.replace_block(x, level, z, block, BLOCK_AIR) {
            break;
        }
        spawn_block_drop(ctx, block, (x, level, z));
        // The half of a bed whose floor went takes the other half, which
        // still has one: a bed hanging half off a ledge is not a bed.
        // Broadcast by `break_bed_partner` itself, because the other half
        // may be in the next chunk and `broken` goes to this one's players.
        break_bed_partner(ctx, (x, level, z), block);
        broken.push(BlockChange {
            global_x: x,
            global_y: level,
            global_z: z,
            block_id: BLOCK_AIR,
        });
    }

    // **And a thing that stands on it, once there is nothing under its feet**
    // ("кровать и другие модели можно заставить левитировать"). A bed, a
    // table, a chest or a barrel does not `needs_support` -- a cube is
    // placeable anywhere, and they are cubes to that rule -- so the floor dug
    // out from under one left it standing on air. Lowered by a bite it
    // follows the top down (`geometry::standing_rest` reads the ground
    // again); with no box under it at all it comes down, as a plant does,
    // and a bed takes its other half with it (`break_bed_partner`).
    //
    // Only when the ground is not something a body could stand on: asked as
    // "no level top" (`standing_drop`) it would also take down a rack's
    // upper row whenever its lower row changed, which is the same rack, and
    // a chest stood on a table, which has legs under it.
    if !primitive_shared::types::is_collidable(ground) {
        if let Some(block) = ctx.world.cached_block(x, y + 1, z) {
            // Over the model that was read, for the run's reason above.
            if primitive_shared::types::is_standing_model(block) && ctx.world.replace_block(x, y + 1, z, block, BLOCK_AIR) {
                // A chest's or a barrel's goods on the floor, as a player's
                // break spills them: the drop below is only the box.
                if primitive_shared::blocks::definition(block).container {
                    spill_chest(ctx, (x, y + 1, z));
                }
                spawn_block_drop(ctx, block, (x, y + 1, z));
                break_bed_partner(ctx, (x, y + 1, z), block);
                broken.push(BlockChange { global_x: x, global_y: y + 1, global_z: z, block_id: BLOCK_AIR });
            }
        }
    }

    // **And the shelves growing out of its sides.**
    //
    // The run above walks straight up, which is where every other
    // supported block in this world lives. A bracket fungus is held by
    // the cell *beside* it (see `types::support_at`), so felling a
    // trunk left its brackets hanging in the air -- the exact fault
    // this function was written to stop, in the one direction it could
    // not see.
    //
    // One ring and no cascade: a bracket holds nothing up, so nothing
    // comes down with it.
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (nx, nz) = (x + dx, z + dz);
        let Some(block) = ctx.world.cached_block(nx, y, nz) else {
            continue;
        };
        if !primitive_shared::types::needs_support(block) {
            continue;
        }
        let (sx, sy, sz) = primitive_shared::types::support_at(block);
        if (nx + sx, y + sy, nz + sz) != (x, y, z) {
            continue; // held by something else, or held from below
        }
        if primitive_shared::types::can_grow_on(block, ground) {
            continue; // whatever is there now still holds it
        }
        if !ctx.world.replace_block(nx, y, nz, block, BLOCK_AIR) {
            continue;
        }
        spawn_block_drop(ctx, block, (nx, y, nz));
        broken.push(BlockChange {
            global_x: nx,
            global_y: y,
            global_z: nz,
            block_id: BLOCK_AIR,
        });
    }

    // **And what hangs under it, all the way down.** Hanging moss, a bine of
    // hop and a stalactite are held by the cell *above* them
    // (`types::support_at`), and the run up from this cell could not see
    // them: a leaf broken out of a crown left its moss hanging from the sky,
    // and a bine of hop four cells long would have lost only its top. Each
    // cell that lets go is the ceiling of the one under it, the cascade the
    // run up keeps.
    let mut ceiling = ground;
    for level in (1..y).rev() {
        let Some(block) = ctx.world.cached_block(x, level, z) else { break };
        if !primitive_shared::types::needs_support(block)
            || primitive_shared::types::support_at(block) != (0, 1, 0)
            || primitive_shared::types::can_grow_on(block, ceiling)
        {
            break;
        }
        if !ctx.world.replace_block(x, level, z, block, BLOCK_AIR) {
            break;
        }
        spawn_block_drop(ctx, block, (x, level, z));
        broken.push(BlockChange { global_x: x, global_y: level, global_z: z, block_id: BLOCK_AIR });
        ceiling = BLOCK_AIR;
    }

    // **And a wild hive stuck to it.** A hive is held by the trunk beside it
    // and by nothing under it (`types::hive_side`), so neither the run up nor
    // the ring above -- which asks `needs_support`, and a hive is not propped,
    // for the reason `felling::take_the_hives` gives -- took one: a log cut
    // out of a standing trunk at the hive's height left the comb hanging in
    // the air. What it held comes down where it hung, as a felled tree's does.
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (nx, nz) = (x + dx, z + dz);
        let Some(block) = ctx.world.cached_block(nx, y, nz) else { continue };
        if primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_WILD_HIVE {
            continue;
        }
        if primitive_shared::types::hive_side(block).step() != (-dx, -dz) || felling::is_wood(ground) {
            continue;
        }
        if !ctx.world.replace_block(nx, y, nz, block, BLOCK_AIR) {
            continue;
        }
        spawn_block_drop(ctx, block, (nx, y, nz));
        broken.push(BlockChange { global_x: nx, global_y: y, global_z: nz, block_id: BLOCK_AIR });
    }
    broken
}

/// `changes`, and whatever stood on any of them and no longer can
/// (`collapse_unsupported`), for a pass that writes the world on its own
/// clock rather than through an edit or the mechanics' step.
///
/// **Why the water's other writers need it**: a lily pad is held up by the
/// whole cell of water under it (`types::floats_on_water`), and the flow's
/// own step already lets go of one as it drains the pond -- its changes go
/// through `collapse_unsupported` in the tick. The drought that takes a
/// swamp's pool down an eighth a look, a spill soaking away and the frost
/// that closes a pool under a lid wrote the same cell and told nobody what
/// lay on it, so a pad stayed where the water had been: "кувшинки остаются
/// в воздухе если воду слить". One read up from each changed cell, and only
/// for those passes' few cells a second.
pub(crate) fn with_what_let_go(ctx: &Arc<Context>, mut changes: Vec<BlockChange>) -> Vec<BlockChange> {
    let mut fallen = Vec::new();
    for change in &changes {
        fallen.extend(collapse_unsupported(ctx, change.global_x, change.global_y, change.global_z));
    }
    changes.extend(fallen);
    changes
}

/// How many of `column` -- the cells stacked directly above a support --
/// come down when that support becomes `ground`.
///
/// Pure, so the cascade can be checked without a world. The cascade is
/// the part worth checking: each cell that empties becomes the ground
/// for the one above it, which is what takes a whole cactus rather than
/// its bottom segment.
pub(crate) fn unsupported_run(
    ground: primitive_shared::types::BlockId,
    column: &[primitive_shared::types::BlockId],
) -> usize {
    use primitive_shared::types::{can_grow_on, support_at, BLOCK_AIR};

    let mut under = ground;
    let mut count = 0;
    for &block in column {
        // **Only what stands on the cell under it.** A bine of hop, hanging
        // moss and a stalactite are held from above (`types::support_at`), so
        // the cell under one is not its ground and air there takes nothing
        // away from it. Asked about the air anyway, a bine was told it could
        // not grow on air -- which it cannot, from *below* -- and the whole
        // of it came down when its lowest cell was cut ("если сломать нижний
        // кусок лианы, падает вся лиана"). What hangs from the cell that went
        // is the run down's business (`collapse_unsupported`), and a thing
        // held from the side is the ring's; the run up stops at either, as
        // it stops at anything that holds itself up.
        if support_at(block) != (0, -1, 0) || can_grow_on(block, under) {
            break;
        }
        count += 1;
        under = BLOCK_AIR;
    }
    count
}

/// Puts what a broken block yields on the ground where it was.
/// Tells every registered mechanic that a cell changed.
///
/// Beside the falling-sand notification rather than inside it: sand is
/// not a mechanic that happens to be registered, it is a field the
/// entity replication path reads directly, and folding the two together
/// would mean the tick loop could no longer ask it what is in the air.
/// One extra uncontended lock on an edit, and nothing at all when
/// nothing is registered.
pub(crate) fn notify_mechanics(ctx: &Arc<Context>, x: i32, y: i32, z: i32) {
    {
        let mut mechanics = ctx.mechanics.lock().unwrap_or_else(|e| e.into_inner());
        if !mechanics.is_empty() {
            mechanics.on_block_changed(x, y, z);
        }
    }
    // The two that keep their own fields rather than living in the
    // registry (see `Context::fires`). They are notified through this
    // one function anyway, so that every edit path -- the player's, the
    // falling sand's, the water's -- reaches all of them or none.
    ctx.fires
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.growth
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.carrion
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.fishing
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.pits
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    ctx.wildfire
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
    // ...and the ground, which looks up from every cell dug for a roof at
    // the edge of what it holds (`logic::upheaval`). A push.
    ctx.upheaval
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .on_block_changed(x, y, z);
}

/// A quake at a column, now: the rumble to everybody in reach, and the
/// shaking twelve seconds later (`Upheaval::start_quake`). What `/quake` and
/// the scenarios call.
pub(crate) fn quake_at(ctx: &Arc<Context>, epicentre: (i32, i32), strength: f32) {
    let handles = ctx.registry.handles();
    let around = cells_of(&handles);
    let world = Arc::clone(&ctx.world);
    let height = |x: i32, z: i32| world.height_at(x, z);
    let edited = |x: i32, y: i32, z: i32| world.is_edited(x, y, z);
    let ground = crate::logic::upheaval::Ground { world: &*ctx.world, height: &height, edited: &edited };
    let outcome = ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner()).start_quake(
        &ground,
        &around,
        epicentre,
        strength,
        ctx.clock.world_days(),
        ctx.clock.day_length_seconds,
    );
    announce_upheaval(ctx, &handles, outcome);
}

/// Where everybody is, as cells, for the passes that look round them.
pub(crate) fn cells_of(handles: &[Arc<players::PlayerHandle>]) -> Vec<(i32, i32, i32)> {
    handles
        .iter()
        .map(|handle| {
            let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
            (
                x.floor() as i32,
                (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                z.floor() as i32,
            )
        })
        .collect()
}

/// One look of `logic::upheaval`, and what it did sent on (`announce_upheaval`).
///
/// The upheaval's lock and the falling blocks' are taken together and let
/// go before anything is announced, for `step_wildfire`'s reason: telling
/// the mechanics reaches the upheaval's own lock again (`notify_mechanics`).
pub(crate) fn step_upheaval(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>], seconds: f32) {
    let around = cells_of(handles);
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let world = Arc::clone(&ctx.world);
    let height = |x: i32, z: i32| world.height_at(x, z);
    let edited = |x: i32, y: i32, z: i32| world.is_edited(x, y, z);
    let ground = crate::logic::upheaval::Ground { world: &*ctx.world, height: &height, edited: &edited };
    let outcome = {
        let mut upheaval = ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner());
        let mut falling = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        upheaval.pass(
            &ground,
            &mut falling,
            &around,
            ctx.settings.view_distance_chunks,
            ctx.clock.world_days(),
            weather,
            ctx.clock.day_length_seconds,
            seconds,
        )
    };
    announce_upheaval(ctx, handles, outcome);
}

/// What an upheaval's look did, sent on: the cells that moved to everybody,
/// the mechanics told of each (the water above all, which may have a new
/// hole to run into), the plants on a cell that went let go of, and the
/// warnings and the shaking to whoever is in reach of them, at the strength
/// they feel (`upheaval::for_listener`).
pub(crate) fn announce_upheaval(
    ctx: &Arc<Context>,
    handles: &[Arc<players::PlayerHandle>],
    outcome: crate::logic::upheaval::Outcome,
) {
    let mut changes = outcome.changes;
    let mut fallen = Vec::new();
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
        fallen.extend(collapse_unsupported(ctx, change.global_x, change.global_y, change.global_z));
    }
    changes.extend(fallen);
    broadcast_changes(ctx, changes);
    if outcome.told.is_empty() {
        return;
    }
    for handle in handles {
        let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        for told in &outcome.told {
            // The listener's copy beside what moved, on a planet: a quake a
            // stride over the date line is felt as a stride, not a lap.
            let x = ctx.world.wrap().near(x, Row::of(z), f64::from(told.at.0));
            let listener = (x as f32, y as f32, z as f32);
            if let Some(felt) = crate::logic::upheaval::for_listener(told, listener) {
                handle.send(ServerMessage::Upheaval { told: felt });
            }
        }
    }
    if ctx.options.logging {
        for told in outcome.told.iter().filter(|t| t.stage == primitive_shared::upheaval::Stage::Event) {
            say!(ctx.admin.log, "[ground] {} at {:.0} {:.0} {:.0}", told.kind.name(), told.at.0, told.at.1, told.at.2);
        }
    }
}

/// One pass of `logic::drought` round everybody, and a notice to each
/// player whose stage of a drought has changed under them: the signs, the
/// drought proper, and its breaking -- the last only to somebody who was
/// told it had begun, so a player walking out of a dry country into a wet
/// one is told it broke, which for them it has.
pub(crate) fn step_drought(
    ctx: &Arc<Context>,
    handles: &[Arc<players::PlayerHandle>],
    land: &mut crate::logic::drought::DroughtLand,
    told: &mut std::collections::HashMap<PlayerId, primitive_shared::drought::Stage>,
) {
    use primitive_shared::drought::Stage;
    use primitive_shared::notice::Notice;
    let around = cells_of(handles);
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let world = Arc::clone(&ctx.world);
    let changes = land.pass(&*ctx.world, &around, weather, |x, z| Some(world.biome_at(x, z)));
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    // A pool going down an eighth lets go of the pads on it.
    broadcast_changes(ctx, with_what_let_go(ctx, changes));

    told.retain(|id, _| handles.iter().any(|h| h.id == *id));
    for handle in handles {
        let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
        let now = crate::logic::drought::stage_here(&*ctx.world, (x as f32, y as f32, z as f32));
        let before = told.get(&handle.id).copied().unwrap_or(Stage::None);
        if now == before {
            continue;
        }
        let notice = match (before, now) {
            (Stage::None, Stage::Signs) => Some(Notice::DroughtSigns),
            (_, Stage::Drought) => Some(Notice::DroughtBites),
            (Stage::Signs | Stage::Drought, Stage::None) => Some(Notice::DroughtBroke),
            _ => None,
        };
        told.insert(handle.id, now);
        if let Some(what) = notice {
            handle.send(ServerMessage::Notice { what });
        }
    }
}

/// Sends a tick's worth of block changes to everybody who can see them.
///
/// Grouped by chunk, so each player gets one batched message per
/// affected chunk rather than one per cell, through the same subscriber
/// index manual edits use. Serialised once per chunk, not once per
/// recipient: every subscriber gets the same bytes, and the shape this
/// replaced deep-cloned the whole change list for each of them just so
/// every writer task could bincode an identical copy.
///
/// A function rather than the loop it was, because four things produce
/// changes now -- the falling sand, the water, the fires going out and
/// the bushes filling -- and four copies of this would be four places to
/// forget the batching in.
pub(crate) fn broadcast_changes(ctx: &Arc<Context>, mut changes: Vec<BlockChange>) {
    // **The water the holders hold, first** (`held`): its levels change with
    // no block changing, so they are told here, at the door every tick's
    // changes come through, whether or not a block moved.
    broadcast_held(ctx);
    if changes.is_empty() {
        return;
    }
    for change in &mut changes {
        change.block_id = as_written(ctx, (change.global_x, change.global_y, change.global_z), change.block_id);
    }
    // **Mods hear about every cell, players about every chunk.** The
    // batching below is a network decision -- one message per chunk
    // rather than one per cell -- and a mod watching for a particular
    // block would have to undo it to be useful. Fired first and with no
    // lock held, which is the rule this whole subsystem rests on.
    for change in &changes {
        block_changed(
            ctx,
            (change.global_x, change.global_y, change.global_z),
            change.block_id,
        );
    }
    let mut by_chunk: std::collections::HashMap<ChunkPos, Vec<BlockChange>> =
        std::collections::HashMap::new();
    for change in changes {
        let (pos, _, _) = ChunkPos::from_global(change.global_x, change.global_z);
        by_chunk.entry(pos).or_default().push(change);
    }
    for (pos, batch) in by_chunk {
        let updates = ServerMessage::BlockUpdates(batch);
        let Some(frame) = players::frame(&updates) else {
            continue;
        };
        for subscriber in ctx.registry.subscribers(pos) {
            subscriber.send_frame(Arc::clone(&frame), &updates);
        }
    }
}

/// **What a change of a cell to air really wrote**: air, or -- where a thing
/// standing in the snow was taken out -- the snow it stood in, which
/// `World::set_block` leaves in its place (`left_in_the_snow`). Every caller
/// tells the clients what it asked for; read back here, at the two choke
/// points, so no client is told of a pit the server does not have. Only
/// fallen snow is taken from the world: anything else written since is
/// another change, with its own message.
pub(crate) fn as_written(ctx: &Arc<Context>, at: (i32, i32, i32), asked: primitive_shared::types::BlockId) -> primitive_shared::types::BlockId {
    if asked != primitive_shared::types::BLOCK_AIR {
        return asked;
    }
    match ctx.world.cached_block(at.0, at.1, at.2) {
        Some(snow) if primitive_shared::dig::fallen_snow(snow).is_some() => snow,
        _ => asked,
    }
}

/// Blood at `at`, told to everybody near enough to see it -- the player it
/// came off and the player who drew it included. See `ServerMessage::Blood`
/// for why nobody predicts it, and why nothing but a blow or an open cut
/// sends it.
///
/// Out to the snapshot's own radius, so blood is seen by exactly the people
/// who can see the body it came off.
pub(crate) fn broadcast_blood(ctx: &Arc<Context>, at: (f64, f64, f64), drops: u8) {
    if drops == 0 {
        return;
    }
    let radius = ctx.settings.interest_radius_blocks;
    for handle in ctx.registry.handles() {
        let near = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let (dx, dy, dz) = (
                state.position.0 - at.0,
                state.position.1 - at.1,
                state.position.2 - at.2,
            );
            dx * dx + dy * dy + dz * dz <= f64::from(radius * radius)
        };
        if near {
            handle.send(ServerMessage::Blood { at, drops });
        }
    }
}

/// A body driven onto sharpened stakes at `at`, told to everybody near
/// enough to hear it -- the victim included. See `ServerMessage::Staked`.
///
/// Out to the same radius blood is, for the same reason: it is heard by the
/// people who can see the body it happened to.
pub(crate) fn broadcast_staked(ctx: &Arc<Context>, at: (f64, f64, f64)) {
    let radius = f64::from(ctx.settings.interest_radius_blocks);
    for handle in ctx.registry.handles() {
        let near = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let (dx, dy, dz) = (state.position.0 - at.0, state.position.1 - at.1, state.position.2 - at.2);
            dx * dx + dy * dy + dz * dz <= radius * radius
        };
        if near {
            handle.send(ServerMessage::Staked { at });
        }
    }
}

/// A sheet of ice gave way at `at`: told to everybody near enough to hear it,
/// the one who stood on it included. See `ServerMessage::IceCracked`.
pub(crate) fn broadcast_ice_cracked(ctx: &Arc<Context>, at: (f64, f64, f64)) {
    let radius = f64::from(ctx.settings.interest_radius_blocks);
    for handle in ctx.registry.handles() {
        let near = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let (dx, dy, dz) = (state.position.0 - at.0, state.position.1 - at.1, state.position.2 - at.2);
            dx * dx + dy * dy + dz * dz <= radius * radius
        };
        if near {
            handle.send(ServerMessage::IceCracked { at });
        }
    }
}

/// Where the blood of a blow comes from on a body standing at `feet`: the
/// chest, a third of a metre under the eye.
///
/// **The point the client sprayed its own blood from, and for its reason.**
/// A burst at the eye is a burst inside the near plane of the player it came
/// off -- half of it clipped and the rest a smear across the frame -- and a
/// third of a metre down it arcs through the bottom of their view instead.
///
/// **...and a body on the ground has its chest on the ground.** A player
/// crawling or lying down was bled on from a metre and a quarter over their
/// back -- the chest of somebody standing there -- so the drops of every blow
/// on a downed player rained down onto the figure out of the air, which is
/// the first half of what the owner saw: "кровь течет на части тела". From
/// inside the body, the drops leave it and fall to the ground beside it.
pub(crate) fn chest_of(feet: (f32, f32, f32), lying: bool) -> (f32, f32, f32) {
    let up = if lying { LYING_CHEST } else { primitive_shared::geometry::EYE_HEIGHT - 0.35 };
    (feet.0, feet.1 + up, feet.2)
}

/// How high the middle of a body on the ground is over its feet: a crawl
/// and a lie both put the chest a hand's breadth off the ground.
pub(crate) const LYING_CHEST: f32 = 0.3;

/// Is this body on the ground -- downed and crawling, or in bed?
pub(crate) fn lying_down(state: &players::PlayerRuntime) -> bool {
    state.vitals.is_downed() || state.sleeping_in.is_some()
}

/// Sends one block change to everybody who has the chunk loaded, and
/// tells the mods.
///
/// **The choke point for `Event::BlockChanged`**, with
/// `broadcast_changes` above. Every path that alters a cell -- a
/// player's edit, the falling sand, the water, a fire going out, a mod's
/// own `set_block` -- ends up in one of these two, which is what makes
/// "anything at all changed a cell" an event that can be honestly
/// promised rather than one that is fired from wherever somebody
/// remembered to.
/// The held water written since the last call (`World::take_held_changes`),
/// to every player who has the chunk, a patch a chunk
/// (`ServerMessage::HeldWater`).
pub(crate) fn broadcast_held(ctx: &Arc<Context>) {
    let written = ctx.world.take_held_changes();
    if written.is_empty() {
        return;
    }
    let mut by_chunk: std::collections::HashMap<ChunkPos, Vec<(u32, u8)>> = std::collections::HashMap::new();
    for ((x, y, z), depth) in written {
        let (pos, lx, lz) = ChunkPos::from_global(x, z);
        let index = primitive_shared::types::Chunk::index(lx, y as usize, lz) as u32;
        let cells = by_chunk.entry(pos).or_default();
        // The last write of a cell is the one that stands.
        cells.retain(|&(i, _)| i != index);
        cells.push((index, depth));
    }
    for (pos, cells) in by_chunk {
        let message = ServerMessage::HeldWater { chunk: pos, cells, whole: false };
        let Some(frame) = players::frame(&message) else {
            continue;
        };
        for subscriber in ctx.registry.subscribers(pos) {
            subscriber.send_frame(Arc::clone(&frame), &message);
        }
    }
}

pub(crate) fn broadcast_block(ctx: &Arc<Context>, at: (i32, i32, i32), block_id: primitive_shared::types::BlockId) {
    let block_id = as_written(ctx, at, block_id);
    block_changed(ctx, at, block_id);
    let (chunk_pos, _, _) = ChunkPos::from_global(at.0, at.2);
    let change = BlockChange {
        global_x: at.0,
        global_y: at.1,
        global_z: at.2,
        block_id,
    };
    for subscriber in ctx.registry.subscribers(chunk_pos) {
        subscriber.send(ServerMessage::BlockUpdate(change));
    }
}

/// Pours what a broken vessel held onto the floor where it stood: a barrel
/// of water (`types::barrel_contents`), or every jug of water in a thing set
/// down (`BLOCK_SET_DOWN`), which drops back as the empty jug it now is.
///
/// **Called from `spawn_block_drop`, which every way a block turns into an
/// item goes through** -- a player's break, a mod's, a floor dug out from
/// under it -- so no path loses the water. The player's break also calls it
/// before the set-down's store is spilled (`net::connection`), because that
/// path empties the store first; a second call finds no water left in it,
/// and a barrel has no store to find twice.
///
/// Rejected for a set-down jug: dropping it full, as it was. Knocking a jug
/// of water over and picking it up full is the one thing a jug on its side
/// does not do, and taking it back by hand (`pick_up_set_down`) is still
/// there for a player who wants the water.
pub(crate) fn tip_out_water(ctx: &Arc<Context>, broken: primitive_shared::types::BlockId, at: (i32, i32, i32)) {
    use primitive_shared::types::{barrel_contents, block_kind, is_set_down, BLOCK_JUG, BLOCK_JUG_WATER};
    let jugs = if let Some((_, jugs)) = barrel_contents(broken) {
        u32::from(jugs)
    } else if is_set_down(broken) {
        let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
        chests.edit(at, |store| {
            let mut jugs = 0;
            for slot in 0..store.slots().len() {
                if store.block_in(slot).is_some_and(|block| block_kind(block) == BLOCK_JUG_WATER) {
                    if let Some(full) = store.take_slot(slot) {
                        jugs += full.count;
                        // A plain jug, not the full one's wear carried over: an
                        // empty jug's wear is what is in it (`jug_contents`),
                        // and a water jug's would read back as grain.
                        //
                        // An empty jug stacks to one and a full one did not:
                        // what the square will not take goes elsewhere in the
                        // store rather than nowhere (`seals::tipped_by_a_fall`).
                        if let Some(rest) = store.put_in_slot(slot, primitive_shared::inventory::Stack::new(BLOCK_JUG, full.count)) {
                            store.add_worn(rest.block, rest.count, rest.damage);
                        }
                    }
                }
            }
            jugs
        })
    } else {
        0
    };
    if jugs == 0 {
        return;
    }
    let written = water::spill(&*ctx.world, at, jugs.saturating_mul(water::SPILL_EIGHTHS_PER_JUG));
    if written.is_empty() {
        return;
    }
    ctx.spills.lock().unwrap_or_else(|e| e.into_inner()).spilled(at);
    let changes: Vec<BlockChange> = written
        .into_iter()
        .map(|((x, y, z), block_id)| {
            notify_mechanics(ctx, x, y, z);
            BlockChange { global_x: x, global_y: y, global_z: z, block_id }
        })
        .collect();
    broadcast_changes(ctx, changes);
}

/// Everything a cell broken into items drops, and **the ids of what it put
/// on the ground** -- which is all the reaper's hand may take
/// (`gather_the_harvest`). Recorded per thread (`items::spawned_by_this_thread`)
/// rather than handed back from each of the dozen spawns below, so a new rule
/// added here cannot forget to say what it dropped.
pub(crate) fn spawn_block_drop(ctx: &Arc<Context>, broken: u16, at: (i32, i32, i32)) -> Vec<primitive_shared::protocol::EntityId> {
    items::spawned_by_this_thread(|| drop_block_items(ctx, broken, at)).1
}

pub(crate) fn drop_block_items(ctx: &Arc<Context>, broken: u16, at: (i32, i32, i32)) {
    // **What was buried under it comes up with it** (`logic::caches`), on
    // every path that breaks a cell into items -- the spade, a mod, the
    // floor collapsing -- before anything else the cell drops.
    logic::caches::unearth_at(ctx, at);
    // The water a vessel held goes on the floor first, before the vessel's
    // own drop reads what is left in it. See `tip_out_water`.
    tip_out_water(ctx, broken, at);
    // ...and a mortar its handfuls, raw or pounded, beside the empty mortar
    // its row drops (`spill_mortar`).
    spill_mortar(ctx, broken, at);
    // ...and a churn's strokes are over (`forget_churn`).
    forget_churn(ctx, broken, at);
    // ...and a spit its piece, as roasted as it was (`spill_spit`), and a
    // grindstone its turns (`forget_grindstone`).
    spill_spit(ctx, broken, at);
    forget_grindstone(ctx, broken, at);
    // **A thing set down drops the thing**, however the cell went: a
    // player's break has already spilled it, and the floor dug out from
    // under it (`collapse_unsupported`) comes only through here.
    if primitive_shared::types::is_set_down(broken) {
        spill_chest(ctx, at);
        return;
    }
    // ...and a butcher's table the cleaver standing in it (`butchery`): not a
    // container to the gesture, so the player's break does not spill it, and
    // every break comes through here.
    if primitive_shared::butchery::is_table(broken) {
        spill_chest(ctx, at);
    }
    // **A jug drops as the jug it was**, contents and all -- see
    // `pick_up_vessel`. Before the drop table, whose answer is a plain jug.
    if primitive_shared::types::opens_as_vessel(broken) {
        let jug = pick_up_vessel(ctx, at);
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        items.spawn_worn(
            jug.block,
            jug.count,
            jug.damage,
            primitive_shared::geometry::wide(centre),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
        return;
    }
    // **A trap lifted with fish in it spills them**, beside the basket. They
    // are in its variant (`types::trap_catch`), which the drop table's plain
    // trap does not carry, and a trap broken rather than emptied was a catch
    // deleted by the wrong button.
    let caught = primitive_shared::types::trap_catch(broken);
    if caught > 0 {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            primitive_shared::types::BLOCK_RAW_FISH,
            u32::from(caught),
            (f64::from(at.0 as f32 + 0.5), f64::from(at.1 as f32 + 0.5), f64::from(at.2 as f32 + 0.5)),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    // **A barrel of grain broken spills the grain**, beside the staves, on
    // the trap's reasoning: the level is its variant, the drop table's empty
    // barrel cannot carry it, and a barrel knocked over is a heap on the
    // ground and not a harvest deleted. Water in a barrel goes into the
    // ground, which is where water goes.
    if let Some((goods, jugs)) = primitive_shared::types::barrel_goods(broken) {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            goods,
            u32::from(jugs) * primitive_shared::inventory::JUG_UNITS,
            (f64::from(at.0 as f32 + 0.5), f64::from(at.1 as f32 + 0.5), f64::from(at.2 as f32 + 0.5)),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    // **A wall in stages gives back what was laid into it** (`build::refund`),
    // which its row cannot say: how many bricks depends on how many courses.
    if let Some(refund) = primitive_shared::build::refund(broken) {
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for (block, count) in refund {
            items.spawn(block, count, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
        }
        return;
    }
    // **A hare lifted is as old as it lay.** On the ground its age is in the
    // carrion map, not in the block (`logic::carrion`), and the drop table
    // can only say a fresh one; a body a day dead picked up was a day's meat
    // made new. Read before the map hears the cell went.
    if primitive_shared::carcass::carried_whole(broken) {
        let age = ctx.carrion.lock().unwrap_or_else(|e| e.into_inner()).age_at(at);
        let carried = primitive_shared::carcass::with_carried_age(primitive_shared::carcass::as_carried(broken), age);
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.3, at.2 as f32 + 0.5);
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            carried,
            1,
            primitive_shared::geometry::wide(centre),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
        return;
    }
    let Some(drop) = primitive_shared::types::block_drop(broken) else {
        return; // water and air leave nothing behind
    };
    // **A harvest out of a pot is what the pot's earth makes of it**
    // (`logic::garden::pot_yield`), and the dose it cost is taken out of the
    // pot here -- before the items are locked, because taking the dose writes
    // the pot and tells the mechanics, and nothing else here holds the items
    // while it does that.
    let count = u32::from(primitive_shared::types::block_drop_count(broken));
    let count = if primitive_shared::garden::is_harvest(broken) {
        let potted = logic::garden::pot_yield(ctx, at, count);
        logic::garden::spend_pot(ctx, at);
        potted
    } else {
        count
    };
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());

    // **Where a field comes from -- and it is not this.** Seed used to
    // fall out of one tuft of grass in four, right here, and that made
    // agriculture free and invisible: a player pulling up fibre in
    // their first minute was already holding a field, so the moment of
    // *becoming a farmer* never happened.
    //
    // Seed comes off wild wheat now -- a stand of real cereal that
    // grows in open, warm, dry country and nowhere else (see
    // `worldgen::Biome::wild_wheat_spacing`). Finding it is the work,
    // and the work is the point. What a tuft of grass gives is fibre,
    // which is what a tuft of grass is.

    // **Half the tufts give no fibre.** Fibre is what a cord is twisted
    // from, six to the cord, and the cord is what every stone tool is
    // lashed with -- so fibre is where the price of a tool is paid, and
    // a meadow that gave a strand per tuft paid it in a minute. One tuft
    // in two, decided by where it grew for the same reason the seed is
    // (above): the same tuft always answers the same way, so nothing is
    // re-rolled and nothing is stored. A reed gives two fibre for one
    // (the "reed fibre" recipe), which is what makes a riverbank the
    // fibre country and a meadow the place you make do. The seed is
    // unaffected: a tuft that carried seed and no fibre still drops the
    // seed, above.
    // Dry grass is the same grass dried, and gives fibre on the same rule.
    if matches!(
        primitive_shared::types::block_kind(broken),
        primitive_shared::types::BLOCK_TALL_GRASS | primitive_shared::types::BLOCK_DRY_GRASS
    ) && !fibrous(at)
    {
        // ...but a tuft with no fibre in it can still have had something
        // living in it. See `bait_from_the_ground`, which is asked before
        // this returns for exactly that reason: half the meadow would
        // otherwise be silently barren of grubs as well.
        if let Some(bait) = bait_from_the_ground(broken, at) {
            items.spawn(bait, 1, primitive_shared::geometry::wide(
                (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5),
            ), (0.0, 0.0, 0.0), None, Instant::now());
        }
        return;
    }

    // **What was living in the ground.** A worm out of dug soil or a dung
    // heap, a grub out of a tuft of grass -- see `bait_from_the_ground` for
    // why it is decided by the cell and not by a die.
    if let Some(bait) = bait_from_the_ground(broken, at) {
        items.spawn(bait, 1, primitive_shared::geometry::wide(
            (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5),
        ), (0.0, 0.0, 0.0), None, Instant::now());
    }

    // Centre of the cell that was just emptied, so the drop pops out of
    // the hole rather than out of its floor.
    let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, at.2 as f32 + 0.5);
    // **The last quarter of a bitten heap of loose ground is a handful**, and
    // so is every quarter still standing when a bite is broken some other
    // way -- the other three came off one a swing (`dig_one_slice`). A whole
    // block broken whole still drops the block. See `build`.
    if let Some((handful, count)) = primitive_shared::build::handfuls_left(broken) {
        items.spawn(handful, count, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
        return;
    }
    items.spawn(
        drop,
        count,
        primitive_shared::geometry::wide(centre),
        (0.0, 0.0, 0.0),
        None,
        Instant::now(),
    );
    // **The seed a harvest carries**, which is what lets a field sow
    // itself again -- see `types::also_drops` for why it is one seed and
    // why it lives there rather than here. Out of the same hole as the
    // harvest: two stacks of two kinds never merge, so the player sees
    // both come out of the plant.
    if let Some((seed, count)) = primitive_shared::types::also_drops(broken) {
        items.spawn(seed, u32::from(count), primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
    }
    // **A lodestone out of one iron cell in eight**, beside the ore. See
    // `lodestone_in`.
    if let Some(stone) = lodestone_in(broken, at) {
        items.spawn(stone, 1, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
    }
}

/// **Whether this iron ore was a lodestone**, and so gives one beside its
/// ore: one cell in eight, off the hash `fibrous` and `bait_from_the_ground`
/// use, and **read off bits 40 to 42** -- clear of the fibre's ninth and the
/// bait's twentieth, the trap `fibrous` names. By the cell rather than a
/// die, for the bait's reason: the same vein cell answers the same way
/// however often it is asked.
///
/// The honest hole, the same as the worm's: ore set down in a new cell and
/// broken again is a new cell asked. It is left open because what it buys
/// is one stone, and one stone is every compass a household makes (the
/// recipe gives it back). Rejected: a lodestone block of its own in the
/// generator -- a second ore to find where the point is that it is found
/// *in the iron*, which is what puts the compass in the iron age.
pub(crate) fn lodestone_in(broken: u16, at: (i32, i32, i32)) -> Option<primitive_shared::types::BlockId> {
    use primitive_shared::types::{block_kind, BLOCK_IRON_ORE, BLOCK_LODESTONE};
    if block_kind(broken) != BLOCK_IRON_ORE {
        return None;
    }
    let mut h = (at.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (at.1 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (at.2 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    ((h >> 40) & 7 == 0).then_some(BLOCK_LODESTONE)
}

/// **What bait was in this cell**, if any: a worm in soil, a grub in grass.
///
/// One cell in four, off the same hash as `fibrous` and for the same reason:
/// it has to be the same answer every time it is asked about the same cell,
/// or a player could stand over one patch of dirt, put it back and dig it
/// again until a worm came out. **Read off different bits from the fibre**
/// -- the trap named in `fibrous`'s own note, fallen into once already: read
/// off the same bits and every fibrous tuft would be a grubby one, and the
/// meadow would sort itself into rich tufts and empty ones.
///
/// A dung heap always has worms in it, which is the only thing dung has ever
/// been good for and the reason it is worth not clearing away.
pub(crate) fn bait_from_the_ground(broken: u16, at: (i32, i32, i32)) -> Option<primitive_shared::types::BlockId> {
    use primitive_shared::types::{
        block_kind, BLOCK_DIRT, BLOCK_DRY_GRASS, BLOCK_DUNG, BLOCK_FARMLAND, BLOCK_GRASS, BLOCK_GRUB,
        BLOCK_TALL_GRASS, BLOCK_WORM,
    };
    let kind = block_kind(broken);
    if kind == BLOCK_DUNG {
        return Some(BLOCK_WORM);
    }
    let bait = match kind {
        BLOCK_DIRT | BLOCK_GRASS | BLOCK_FARMLAND => BLOCK_WORM,
        BLOCK_TALL_GRASS | BLOCK_DRY_GRASS => BLOCK_GRUB,
        _ => return None,
    };
    let mut h = (at.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (at.1 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (at.2 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    // **A worm in one cell of soil in eight, a grub in one tuft in
    // sixteen**, both well clear of the fibre's ninth bit.
    //
    // It was one in four for both, and a player pulling grass for cord --
    // which is the first thing anybody does, over and over -- came away
    // with a pocketful of larvae they could not even eat ("личинки падают
    // слишком часто"). Grass is pulled by the armful and soil is dug by
    // the block, so the tuft is the rarer of the two: bait should be a
    // small find, not the yield of the meadow.
    let mask = if bait == BLOCK_GRUB { 15 } else { 7 };
    ((h >> 20) & mask == 0).then_some(bait)
}

/// Did this tuft of grass give fibre?
///
/// One in two, by a hash of the cell rather than a die roll: it has to
/// be the same answer every time it is asked about the same tuft, or a
/// player standing over one cell could re-roll it. The mixing is the one
/// from `logic::rng`'s splitmix, cut down to the three coordinates, and
/// the answer is read off the ninth bit.
///
/// **There used to be a second answer read off the low two bits** -- one
/// tuft in four carried seed. Seed comes off wild wheat now (see the
/// note in `spawn_block_drop`), and the reason the two answers were
/// taken from different bits is recorded here because it is the trap
/// anybody adding a third one will fall into: read off the same bits,
/// every seeded tuft would have been a fibrous one, and the meadow would
/// have been sorted into rich tufts and empty ones.
pub(crate) fn fibrous(at: (i32, i32, i32)) -> bool {
    let mut h = (at.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (at.1 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (at.2 as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    (h >> 8) & 1 == 0
}

/// Kills whoever is standing where the trunk is about to land.
///
/// **A tree that falls on you kills you**, and it is the one thing in
/// this game that does not take a fraction of your health first. The
/// reasons it is not damage: a five-metre trunk is not a punch, the
/// number would have to be balanced against armour that is not armour
/// against *this*, and a player who survived it at two hearts would
/// have learnt nothing about standing under a tree they are cutting.
///
/// It is avoidable, and that is what makes it fair rather than cruel:
/// which way a tree goes is decided by its lean, the room around it and
/// the ground under it (see `logic::felling`) -- all of it visible from
/// where the player is standing, all of it the same every time, and the
/// feller's own cell is the tie-break that keeps a tree with a choice
/// from picking them.
///
/// The whole player box is tested against the whole cell, rather than
/// the cell their feet are in: a trunk laid through the square next to
/// you catches you if you are leaning into it, which is what a metre of
/// wood at head height does.
pub(crate) fn crush_anyone_under(
    ctx: &Arc<Context>,
    laid: &[((i32, i32, i32), primitive_shared::types::BlockId)],
) {
    use primitive_shared::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};

    if laid.is_empty() {
        return;
    }
    for handle in ctx.registry.handles() {
        let outcome = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.vitals.is_dead() {
                continue;
            }
            let (px, py, pz) = state.position;
            if !px.is_finite() || !py.is_finite() || !pz.is_finite() {
                continue;
            }
            let hit = laid.iter().any(|&((cx, cy, cz), _)| {
                px + f64::from(PLAYER_HALF_WIDTH) > f64::from(cx as f32)
                    && px - f64::from(PLAYER_HALF_WIDTH) < f64::from(cx as f32 + 1.0)
                    && pz + f64::from(PLAYER_HALF_WIDTH) > f64::from(cz as f32)
                    && pz - f64::from(PLAYER_HALF_WIDTH) < f64::from(cz as f32 + 1.0)
                    && py + f64::from(PLAYER_HEIGHT) > f64::from(cy as f32)
                    && py < f64::from(cy as f32 + 1.0)
            });
            if !hit {
                continue;
            }
            // Whatever they had left. `hurt` is the one path that
            // announces a death, drops the pack and fires the hooks --
            // see `report_vitals` -- and going round it to set health to
            // zero would be a death nobody hears about.
            state.vitals.hurt(f32::MAX, "was crushed by a falling tree")
        };
        report_vitals(ctx, &handle, outcome);
    }
    // **And whatever animal stands there, on the same terms.** Only players
    // were asked, so a deer, a boar or a tethered horse in the lane of a
    // falling trunk lived on inside the logs written over it -- standing in
    // a wall of wood, where nothing in the animals' step gets a body out of
    // a solid. A falling stone already kills them (`collapse`); a tree that
    // spared them would be the one weight in the game that knows who it is
    // landing on. Killed through `Animals::hurt`, the one way to die, so the
    // carcass is laid where a carcass can lie.
    let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
    let under: Vec<primitive_shared::protocol::EntityId> = animals
        .states()
        .into_iter()
        .filter_map(|state| {
            let primitive_shared::protocol::EntityKind::Animal { species, .. } = state.kind else {
                return None;
            };
            let (hx, _, hz) = species.half_extents();
            let (ax, ay, az) = (state.x, state.y, state.z);
            let (hx, hz, height) = (f64::from(hx), f64::from(hz), f64::from(species.height()));
            laid.iter()
                .any(|&((cx, cy, cz), _)| {
                    ax + hx > f64::from(cx)
                        && ax - hx < f64::from(cx) + 1.0
                        && az + hz > f64::from(cz)
                        && az - hz < f64::from(cz) + 1.0
                        && ay + height > f64::from(cy)
                        && ay < f64::from(cy) + 1.0
                })
                .then_some(state.id)
        })
        .collect();
    for id in under {
        let _ = animals.hurt(id, f32::MAX);
    }
}

/// Empties a chest into the world, because the block holding it is gone.
///
/// One dropped stack per slot rather than one per block: forty items
/// popping out of a broken chest is fine, five thousand is a server
/// falling over. The stacks land in the cell the chest was in, which is
/// now air, so they are reachable.
/// Brings a tree down, because its base was just cut.
///
/// Does nothing unless the cell that was broken was the bottom of a
/// standing trunk, so the break path can call it unconditionally --
/// `felling::fell` is the one that decides, and it decides from the
/// world rather than from anything the client said.
///
/// **What it does is edits**, through exactly the paths a player's own
/// edit takes: the falling sand is told, the cell mechanics are told,
/// and the changes go out through the same batching every other tick's
/// worth of changes uses. A tree that came down by a private route
/// would be a tree the water and the fires never heard about.
pub(crate) fn fell_tree(
    ctx: &Arc<Context>,
    stump: (i32, i32, i32),
    feller: Option<&Arc<players::PlayerHandle>>,
) -> u32 {
    // Where the axe was swung from, as a cell. The last of the four
    // things that decide which way the tree goes -- see `felling`.
    let from = feller.map(|handle| {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let (px, _, pz) = state.position;
        (px.floor() as i32, pz.floor() as i32)
    });
    // **Whatever the biome.** This asked the biome whether its trees had a
    // crown and did not fell a dead forest's bare poles at all, because
    // felling one cleared seven blocks and laid three ("в мёртвом лесу
    // деревья при рубке пропадают"). The trunk vanished because a fall kept
    // two thirds of it; a fall gives back every log now, so a dead tree
    // comes down as any other does -- and left standing, it was a pole on
    // air over the cut ("вообще не падают"). See `felling`'s module note.
    let plan = felling::fell(stump, |x, y, z| ctx.world.cached_block(x, y, z), from);
    if plan.is_empty() {
        return 0;
    }
    bring_down(ctx, stump, plan, feller)
}

/// **The second half of felling: a planned fall carried out** -- the cells
/// cleared, the fall told to every client, the logs written when it lands
/// (`land_trees`), and what it shook loose dropped at `stump`. Split out of
/// `fell_tree` for a tree nobody felled: a burnt one going over on its own
/// (`settle_burnt_trees`) falls by every one of these steps, or it would be
/// a tree the water, the fires and the mods never heard come down.
pub(crate) fn bring_down(
    ctx: &Arc<Context>,
    stump: (i32, i32, i32),
    plan: felling::Felled,
    feller: Option<&Arc<players::PlayerHandle>>,
) -> u32 {
    use primitive_shared::types::BLOCK_AIR;
    // **Asked before anything moves**, because a veto has to leave the
    // tree standing rather than put it back up. The plan is already
    // worked out, so the count a mod is shown is the real one -- an
    // event that said "a tree is coming down, somewhere, somehow" would
    // not be enough to decide anything with.
    if !tree_felled(
        ctx,
        feller.map(|h| h.id).unwrap_or(0),
        stump,
        (plan.cleared.len() + plan.laid.len()) as u32,
    ) {
        return 0;
    }
    // **Crushing is when it lands** (`land_trees`), not when the axe goes
    // through: the trunk is in the air for `fall::FALL_SECONDS`, and the
    // player under it is the one standing where it comes down.

    // The picture of the fall (`fall::TreeFall`): the logs where they will
    // lie, and everything else that came down where it stood. The cells the
    // laid logs stood in are drawn by those logs.
    let mut fall = primitive_shared::fall::TreeFall {
        stump,
        toward: (plan.toward.0 as i8, plan.toward.1 as i8),
        drop: plan.drop as i8,
        laid: plan.laid.clone(),
        falling: Vec::new(),
    };
    let stood: std::collections::HashSet<(i32, i32, i32)> = fall.stood_cells().collect();

    let mut changes: Vec<BlockChange> = Vec::new();
    // **A tree that comes down shakes its apples loose**, onto the ground
    // with the sticks -- what picking each by hand would have given, read
    // before the cell is cleared because afterwards it is air. Without it
    // an apple tree felled in fruit took its apples with the leaves they
    // hung in: the one food a player had walked to, deleted by the axe.
    let mut shaken: Vec<(primitive_shared::types::BlockId, u32)> = Vec::new();
    // **A prickly pear's crown comes down as what its clumps are**: their
    // pads and whatever fruit was on them, as cutting each would give
    // (`types::block_drop_count`, `also_drops`) -- not as the sticks a
    // handful of leaves is. Counted out of the leaves' sticks below.
    let mut pad_clumps = 0u32;
    // Cleared first and laid second, and the order matters for one cell:
    // the butt of a trunk that had nowhere to go lands in the stump's
    // own hole, which is a cell the clearing pass may also have touched.
    for (x, y, z) in plan.cleared {
        let was = ctx.world.cached_block(x, y, z);
        if let Some(block) = was.filter(|&b| !primitive_shared::types::is_air(b) && !primitive_shared::types::is_liquid(b)) {
            if !stood.contains(&(x, y, z)) {
                fall.falling.push(((x, y, z), block));
            }
        }
        // **A snag felled out of its pool leaves the pool**, the way cutting
        // one piece of it does (`types::block_residue`): its drowned pieces
        // are the water they stood in, and air there was a hole in the swamp.
        let left = if was.is_some_and(primitive_shared::types::stands_in_water) {
            primitive_shared::types::BLOCK_WATER
        } else {
            BLOCK_AIR
        };
        if !ctx.world.set_block(x, y, z, left) {
            continue;
        }
        if let Some(clump) = was.filter(|&b| primitive_shared::types::block_kind(b) == primitive_shared::types::BLOCK_CACTUS) {
            pad_clumps += 1;
            let pads = (primitive_shared::types::BLOCK_CACTUS, u32::from(primitive_shared::types::block_drop_count(clump)));
            for (drop, count) in std::iter::once(pads).chain(primitive_shared::types::also_drops(clump).map(|(d, c)| (d, u32::from(c)))) {
                match shaken.iter_mut().find(|(kind, _)| *kind == drop) {
                    Some((_, total)) => *total += count,
                    None => shaken.push((drop, count)),
                }
            }
        } else if let Some((drop, fruit)) = was
            .filter(|&b| primitive_shared::types::picks_by_hand(b))
            .and_then(|b| Some((primitive_shared::types::block_drop(b)?, b)))
        {
            let count = u32::from(primitive_shared::types::block_drop_count(fruit));
            match shaken.iter_mut().find(|(kind, _)| *kind == drop) {
                Some((_, total)) => *total += count,
                None => shaken.push((drop, count)),
            }
        }
        changes.push(BlockChange {
            global_x: x,
            global_y: y,
            global_z: z,
            // What was written, not air: a snag felled out of its pool left
            // water on the server and told every client there was a hole.
            block_id: left,
        });
    }
    // **The logs are written when they land** (`land_trees`), on the tick the
    // picture of the fall has them down -- not now, while every client is
    // still drawing them in the air.
    let laid_count = plan.laid.len() as u32;
    if !plan.laid.is_empty() {
        let due = ctx.clock.tick() + primitive_shared::fall::landing_ticks(ctx.settings.tick_rate_hz);
        ctx.tree_falls.lock().unwrap_or_else(|e| e.into_inner()).push(TreeComingDown {
            due,
            stump,
            laid: plan.laid,
            wood: plan.wood,
        });
    }
    // **What hung under the crown comes down with it**: a bine of hop or the
    // moss under a crown the canopy box did not reach -- a bine hangs five
    // cells down a trunk -- held by a leaf that is air now
    // (`collapse_unsupported`, the run down).
    let cleared: Vec<(i32, i32, i32)> =
        changes.iter().filter(|c| c.block_id == BLOCK_AIR).map(|c| (c.global_x, c.global_y, c.global_z)).collect();
    for (x, y, z) in cleared {
        let below = ctx.world.cached_block(x, y - 1, z);
        if below.is_some_and(|b| primitive_shared::types::support_at(b) == (0, 1, 0)) {
            changes.extend(collapse_unsupported(ctx, x, y, z));
        }
    }

    // Everything that watches cells hears about every one of them, on
    // the same terms a player's edit gets.
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        for change in &changes {
            sim.on_block_changed(change.global_x, change.global_y, change.global_z);
        }
    }
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    ctx.metrics
        .block_edits
        .fetch_add(changes.len() as u64, Ordering::Relaxed);

    // Timber there was no room to lay, and whatever the crown was worth.
    // On the ground at the stump rather than in the player's pack: a
    // tree that filled your bag from across the clearing would be a tree
    // you never have to walk to.
    let at = (
        stump.0 as f32 + 0.5,
        stump.1 as f32 + 0.5,
        stump.2 as f32 + 0.5,
    );
    // ...and the twigs of a tree of branches, which are sticks already.
    //
    // **Unless the tree was on fire** (`wildfire::burnt`, a twig burnt
    // through under it): what a fire brings down is char and embers, not
    // timber and kindling a hand could carry off. Its spare logs are ash if
    // they had burnt out and nothing if they were still alight, and its
    // twigs were the fire's.
    let burnt_wood = primitive_shared::types::block_kind(plan.wood);
    let fire_took = matches!(
        burnt_wood,
        primitive_shared::types::BLOCK_BURNING_LOG | primitive_shared::types::BLOCK_CHARRED_LOG
    );
    let twigs = if fire_took { 0 } else { plan.twigs };
    let sticks = felling::sticks_from(plan.leaves.saturating_sub(pad_clumps)) + felling::sticks_from_twigs(twigs);
    let spare = if burnt_wood == primitive_shared::types::BLOCK_BURNING_LOG { 0 } else { plan.spare };
    let timber = if fire_took {
        primitive_shared::types::BLOCK_ASH
    } else {
        // Off a standing tree, so green (`wood`, "seasoning").
        primitive_shared::wood::green(plan.wood)
    };
    if spare > 0 || sticks > 0 {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        if spare > 0 {
            items.spawn(
                timber,
                spare,
                primitive_shared::geometry::wide(at),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        if sticks > 0 {
            items.spawn(
                primitive_shared::types::BLOCK_STICK,
                sticks,
                primitive_shared::geometry::wide(at),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
    }
    if !shaken.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for (drop, count) in shaken {
            items.spawn(drop, count, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }
    // **A tree comes down with the hives that were on it**
    // (`felling::Felled::hives`). Their cells were cleared with the rest of
    // the trunk above; this is what they held. Nothing holds a hive up
    // (`blocks`, `propped: false`), so before this a felled oak left its
    // comb hanging five cells up over an empty stump, still filling and
    // still stinging.
    //
    // **What it gives is what a hand in it would have given** -- the honey,
    // or the wax of an empty comb (`types::block_drop`) -- at the stump with
    // the timber, and not the emptied comb back: there is no trunk left to
    // stick it to.
    //
    // **And the bees have the feller.** Without the stings the axe would be
    // the way to take honey for nothing, and the whole price of a hive is
    // the bees (`bees`). No held item is read: an axe is what fells a tree,
    // and a fire lit under it still calms them (`hive_is_smoked`).
    for (cell, hive) in plan.hives {
        if let Some(drop) = primitive_shared::types::block_drop(hive) {
            let count = u32::from(primitive_shared::types::block_drop_count(hive));
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
                drop,
                count,
                primitive_shared::geometry::wide(at),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        if let Some(handle) = feller {
            sting_from_bees(ctx, handle, hive, cell, None);
        }
    }

    let count = changes.len() as u32 + laid_count;
    // Told before the cells it clears, so a client has the falling trunk in
    // hand on the frame the standing one goes.
    if !fall.laid.is_empty() || !fall.falling.is_empty() {
        ctx.registry.broadcast(ServerMessage::TreeFall(Box::new(fall)));
    }
    broadcast_changes(ctx, changes);
    count
}

/// A felled tree on its way down: its logs and where they go, written when
/// the tick comes (`land_trees`).
pub struct TreeComingDown {
    /// The server tick it lands on.
    due: u64,
    stump: (i32, i32, i32),
    laid: Vec<((i32, i32, i32), primitive_shared::types::BlockId)>,
    wood: primitive_shared::types::BlockId,
}

/// **The trees whose fall is over by `tick` land**: their logs written where
/// the picture of the fall ends (`fall::TreeFall::laid_pose`), and whoever is
/// standing there crushed. The ground under them is left as it was, lips and
/// all (see `felling::Felled`).
///
/// **A cell taken while the trunk was in the air keeps what took it** -- a
/// block put down in the lane -- and that log is dropped at the stump as
/// timber, as a log with no room always was: a tree that wrote itself over a
/// wall built in the second it fell would be a way to delete walls. What is
/// there is asked again here rather than trusted from the plan, for the same
/// reason.
///
/// `u64::MAX` lands every tree still falling, which is what the shutdown does
/// before it saves: a world closed in the second a tree was coming down must
/// not lose the tree.
pub(crate) fn land_trees(ctx: &Arc<Context>, tick: u64) {
    let landing: Vec<TreeComingDown> = {
        let mut falls = ctx.tree_falls.lock().unwrap_or_else(|e| e.into_inner());
        if falls.is_empty() {
            return;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = falls.drain(..).partition(|fall| fall.due <= tick);
        *falls = waiting;
        due
    };
    for fall in landing {
        crush_anyone_under(ctx, &fall.laid);
        let mut changes: Vec<BlockChange> = Vec::new();
        let mut spare = 0u32;
        // The tall plants a log came down on: see below.
        let mut crushed: Vec<((i32, i32, i32), primitive_shared::types::BlockId)> = Vec::new();
        for &((x, y, z), block) in &fall.laid {
            let was = ctx.world.cached_block(x, y, z);
            let free = was.is_some_and(|here| {
                matches!(primitive_shared::types::layer_placement(here, block), Some(primitive_shared::types::Placement::Fresh))
            });
            if !free || !ctx.world.set_block(x, y, z, block) {
                spare += 1;
                continue;
            }
            changes.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: block });
            if let Some(plant) = was.filter(|&b| primitive_shared::types::is_tall_plant(b)) {
                crushed.push(((x, y, z), plant));
            }
        }
        // **A trunk that comes down on a tall plant flattens all of it.** The
        // log is written over the half it lies in, as over any tuft
        // (`types::layer_placement`), and the other half stood on: an oak
        // felled into high grass lay under a row of seed heads standing on
        // its bark, nine for nine logs, on the server and on every screen --
        // the trunk drawn buried in a meadow that grew out of it. The other
        // half goes the way a pulled plant's does (`break_bed_partner`),
        // taken only while it is still that plant's, after every log is down
        // so a log laid in the upper cell is not taken back out.
        for (cell, plant) in crushed {
            crate::break_bed_partner(ctx, cell, plant);
        }
        {
            let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            for change in &changes {
                sim.on_block_changed(change.global_x, change.global_y, change.global_z);
            }
        }
        for change in &changes {
            notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
        }
        ctx.metrics.block_edits.fetch_add(changes.len() as u64, Ordering::Relaxed);
        if spare > 0 {
            let at = (fall.stump.0 as f32 + 0.5, fall.stump.1 as f32 + 0.5, fall.stump.2 as f32 + 0.5);
            // ...and a burnt log with no room is the ash it breaks into, as
            // `bring_down` drops a burnt tree's spare: char is not an item.
            let timber = match primitive_shared::types::block_kind(fall.wood) {
                primitive_shared::types::BLOCK_CHARRED_LOG | primitive_shared::types::BLOCK_BURNING_LOG => {
                    primitive_shared::types::BLOCK_ASH
                }
                _ => primitive_shared::wood::green(fall.wood),
            };
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
                timber,
                spare,
                primitive_shared::geometry::wide(at),
                (0.0, 0.0, 0.0),
                None,
                Instant::now(),
            );
        }
        broadcast_changes(ctx, changes);
    }
}

/// Brings down a palm's crown that the cell just emptied at `broken` was
/// holding up -- its heart, or the top piece of trunk under the heart -- and
/// says how many cells came down.
///
/// Beside `fell_tree` and called straight after it by every break path,
/// because it is the other half of the same picture: felling takes a crown
/// down with a trunk cut *below* the top, and this takes it down when the
/// cut is the top itself. See `felling::unheld_palm_crown` for which cells
/// that is and why.
///
/// **What comes down is what a felled crown gives**, not what breaking each
/// frond by hand would: the coconuts shaken loose onto the ground (a player
/// who broke a heart to get at the nuts must not lose them), and a stick
/// per handful of fronds by `felling::sticks_from`. A frond torn by hand is
/// fibre; twenty of them for one swing at the heart would make the heart
/// the way to farm fibre, which is a chore with one right answer.
pub(crate) fn drop_unheld_palm_crown(ctx: &Arc<Context>, broken: (i32, i32, i32)) -> u32 {
    use primitive_shared::types::{block_drop, block_drop_count, picks_by_hand, BLOCK_AIR, BLOCK_STICK};

    let falling = felling::unheld_palm_crown(broken, |x, y, z| ctx.world.cached_block(x, y, z));
    if falling.is_empty() {
        return 0;
    }
    let mut changes: Vec<BlockChange> = Vec::new();
    let mut shaken: Vec<(primitive_shared::types::BlockId, u32)> = Vec::new();
    for (x, y, z) in falling {
        let was = ctx.world.cached_block(x, y, z);
        if !ctx.world.set_block(x, y, z, BLOCK_AIR) {
            continue;
        }
        if let Some((drop, fruit)) = was.filter(|&b| picks_by_hand(b)).and_then(|b| Some((block_drop(b)?, b))) {
            let count = u32::from(block_drop_count(fruit));
            match shaken.iter_mut().find(|(kind, _)| *kind == drop) {
                Some((_, total)) => *total += count,
                None => shaken.push((drop, count)),
            }
        }
        changes.push(BlockChange {
            global_x: x,
            global_y: y,
            global_z: z,
            block_id: BLOCK_AIR,
        });
    }
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        for change in &changes {
            sim.on_block_changed(change.global_x, change.global_y, change.global_z);
        }
    }
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    ctx.metrics
        .block_edits
        .fetch_add(changes.len() as u64, Ordering::Relaxed);

    // In the emptied cell, which is air now, so the drops fall out of the
    // crown onto the sand under it rather than appearing at somebody's feet.
    let at = (broken.0 as f32 + 0.5, broken.1 as f32 + 0.5, broken.2 as f32 + 0.5);
    let sticks = felling::sticks_from(changes.len() as u32);
    if sticks > 0 || !shaken.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        if sticks > 0 {
            items.spawn(BLOCK_STICK, sticks, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
        for (drop, count) in shaken {
            items.spawn(drop, count, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }

    let count = changes.len() as u32;
    broadcast_changes(ctx, changes);
    count
}

/// **Brings down a crown that the cell just emptied at `broken` left joined
/// to no wood**, and says how many cells came down. Beside
/// `drop_unheld_palm_crown` and called after it by the break path, for every
/// other crown: see `felling::orphaned_crown` for which leaves those are.
///
/// What comes down is a felled crown's: the fruit shaken loose and a stick a
/// handful of leaves (`felling::sticks_from`), at the cut -- and what hung
/// under each leaf, the moss and the hop, with it (`collapse_unsupported`).
pub(crate) fn drop_orphaned_crown(ctx: &Arc<Context>, broken: (i32, i32, i32)) -> u32 {
    use primitive_shared::types::{block_drop, block_drop_count, picks_by_hand, BLOCK_AIR, BLOCK_STICK};

    let falling = felling::orphaned_crown(broken, |x, y, z| ctx.world.cached_block(x, y, z));
    if falling.is_empty() {
        return 0;
    }
    let mut changes: Vec<BlockChange> = Vec::new();
    let mut shaken: Vec<(primitive_shared::types::BlockId, u32)> = Vec::new();
    for &(x, y, z) in &falling {
        let was = ctx.world.cached_block(x, y, z);
        if !ctx.world.set_block(x, y, z, BLOCK_AIR) {
            continue;
        }
        if let Some((drop, fruit)) = was.filter(|&b| picks_by_hand(b)).and_then(|b| Some((block_drop(b)?, b))) {
            let count = u32::from(block_drop_count(fruit));
            match shaken.iter_mut().find(|(kind, _)| *kind == drop) {
                Some((_, total)) => *total += count,
                None => shaken.push((drop, count)),
            }
        }
        changes.push(BlockChange { global_x: x, global_y: y, global_z: z, block_id: BLOCK_AIR });
    }
    let mut hanging = Vec::new();
    for &(x, y, z) in &falling {
        hanging.extend(collapse_unsupported(ctx, x, y, z));
    }
    changes.extend(hanging);
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        for change in &changes {
            sim.on_block_changed(change.global_x, change.global_y, change.global_z);
        }
    }
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    ctx.metrics.block_edits.fetch_add(changes.len() as u64, Ordering::Relaxed);
    let at = (broken.0 as f32 + 0.5, broken.1 as f32 + 0.5, broken.2 as f32 + 0.5);
    let sticks = felling::sticks_from(falling.len() as u32);
    if sticks > 0 || !shaken.is_empty() {
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        if sticks > 0 {
            items.spawn(BLOCK_STICK, sticks, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
        for (drop, count) in shaken {
            items.spawn(drop, count, primitive_shared::geometry::wide(at), (0.0, 0.0, 0.0), None, Instant::now());
        }
    }
    let count = changes.len() as u32;
    broadcast_changes(ctx, changes);
    count
}

/// What comes down when the ground under a plant goes.
///
/// Worldgen refuses to plant grass on rock, but until this existed
/// nothing enforced the rule afterwards: mine the dirt out from under a
/// tuft and it hung in the air with daylight beneath it.
#[cfg(test)]
mod lock_order_tests {
    /// The lock order `Context::upheaval` states, read off the source: no
    /// scope that holds the falling blocks' lock calls `notify_mechanics`.
    ///
    /// **A source scan and not a running test**, because the failure is two
    /// threads each holding one lock, and the window is a few instructions
    /// wide -- a test that tried to race it would pass a thousand times and
    /// prove nothing. The shape is narrow enough to read: a `let` that takes
    /// `falling.lock()` lives until its block closes or it is dropped, and
    /// nothing in between may tell the mechanics.
    #[test]
    fn no_edit_path_tells_the_mechanics_while_holding_the_falling_blocks() {
        let sources = [
            ("lib.rs", include_str!("../lib.rs")),
            ("tick.rs", include_str!("../tick.rs")),
            ("saving.rs", include_str!("../saving.rs")),
            ("console.rs", include_str!("../console.rs")),
            ("events.rs", include_str!("../events.rs")),
            ("acts/breaking.rs", include_str!("breaking.rs")),
            ("acts/burning.rs", include_str!("burning.rs")),
            ("acts/chests.rs", include_str!("chests.rs")),
            ("acts/corpses.rs", include_str!("corpses.rs")),
            ("acts/crafting.rs", include_str!("crafting.rs")),
            ("acts/creatures.rs", include_str!("creatures.rs")),
            ("acts/fishing.rs", include_str!("fishing.rs")),
            ("acts/hands.rs", include_str!("hands.rs")),
            ("acts/sleep.rs", include_str!("sleep.rs")),
            ("acts/trail.rs", include_str!("trail.rs")),
            ("acts/vitals.rs", include_str!("vitals.rs")),
            ("acts/wearing.rs", include_str!("wearing.rs")),
            ("net/connection.rs", include_str!("../net/connection.rs")),
            ("logic/api_impl.rs", include_str!("../logic/api_impl.rs")),
        ];
        let mut held_scopes = 0;
        for (file, text) in sources {
            let lines: Vec<&str> = text.lines().collect();
            for (at, line) in lines.iter().enumerate() {
                let trimmed = line.trim_start();
                if !(trimmed.starts_with("let mut sim =") || trimmed.starts_with("let sim =")) || !line.contains("falling.lock()") {
                    continue;
                }
                held_scopes += 1;
                let indent = line.len() - trimmed.len();
                for later in &lines[at + 1..] {
                    let later_trimmed = later.trim_start();
                    let later_indent = later.len() - later_trimmed.len();
                    if !later_trimmed.is_empty() && later_indent < indent {
                        break;
                    }
                    if later_trimmed.starts_with("drop(sim)") {
                        break;
                    }
                    assert!(
                        !later.contains("notify_mechanics("),
                        "{file}:{}: `notify_mechanics` is called with the falling blocks' lock held -- let `sim` go first (`Context::upheaval`)",
                        at + 1
                    );
                }
            }
        }
        assert!(held_scopes > 10, "the scan found only {held_scopes} falling-block scopes; it is not reading what it thinks");
    }
}

#[cfg(test)]
mod support_tests {
    use super::unsupported_run;
    use primitive_shared::types::{
        BLOCK_AIR, BLOCK_CACTUS, BLOCK_DIRT, BLOCK_GRASS, BLOCK_SAND, BLOCK_STICK, BLOCK_STONE,
        BLOCK_TALL_GRASS,
    };

    #[test]
    fn a_tuft_falls_when_its_soil_does() {
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_TALL_GRASS]), 1);
        assert_eq!(unsupported_run(BLOCK_STONE, &[BLOCK_TALL_GRASS]), 1);
    }

    #[test]
    fn a_tuft_on_soil_stays_where_it_is() {
        assert_eq!(unsupported_run(BLOCK_GRASS, &[BLOCK_TALL_GRASS]), 0);
        assert_eq!(unsupported_run(BLOCK_DIRT, &[BLOCK_TALL_GRASS]), 0);
    }

    #[test]
    fn a_whole_cactus_comes_down_rather_than_its_bottom_segment() {
        // The cascade: each emptied cell becomes the ground for the one
        // above it. Without that, digging the sand out from under a
        // cactus leaves three quarters of it floating.
        let cactus = [BLOCK_CACTUS; 4];
        assert_eq!(unsupported_run(BLOCK_AIR, &cactus), 4);
        // ...and none of it if the sand is still there.
        assert_eq!(unsupported_run(BLOCK_SAND, &cactus), 0);
    }

    #[test]
    fn the_collapse_stops_at_the_first_thing_that_can_hold_itself_up() {
        // The run stops at the first thing that holds: a cactus on its sand
        // keeps standing, and nothing stacked over it is asked about -- and
        // with the sand gone it goes and so does what was on it, because air
        // holds nothing.
        assert_eq!(unsupported_run(BLOCK_SAND, &[BLOCK_CACTUS, BLOCK_STICK]), 0);
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_CACTUS, BLOCK_STICK]), 2);
    }

    #[test]
    fn nothing_falls_out_of_an_empty_column() {
        assert_eq!(unsupported_run(BLOCK_AIR, &[]), 0);
    }

    #[test]
    fn cutting_the_lowest_cell_of_a_bine_leaves_the_rest_hanging_from_its_bough() {
        // The run up from the cut cell meets the bine above it, which is held
        // by the bough over it and not by the air the cut left: none of it
        // comes down. The same for moss under a crown and a stalactite under
        // its roof.
        use primitive_shared::types::{BLOCK_HANGING_MOSS, BLOCK_HOP, BLOCK_STALACTITE};
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_HOP; 4]), 0);
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_HANGING_MOSS]), 0);
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_STALACTITE]), 0);
        // ...and a tuft under a bine still goes with its soil, and stops the
        // run where the bine begins.
        assert_eq!(unsupported_run(BLOCK_AIR, &[BLOCK_TALL_GRASS, BLOCK_HOP, BLOCK_HOP]), 1);
    }
}
