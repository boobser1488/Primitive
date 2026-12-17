//! **The garden on the server**: the mow's handful, a plant dug up whole, a
//! pot fed, and what a pot's earth does to a harvest.
//!
//! The rules are `primitive_shared::garden`, because the client has to
//! predict the same mow and the same careful dig; what is here is only the
//! part that writes the world and fills the pack, and it is here because the
//! server is the only side allowed to do either. The clocks live where the
//! other clocks do -- the wilting in `rot`, the regrowing turf and the pot's
//! pace in `growth` -- so that a restart, a save and an unloaded chunk treat
//! them as they treat every other thing that changes on its own.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use primitive_shared::garden;
use primitive_shared::notice::Notice;
use primitive_shared::protocol::{BlockChange, ServerMessage};
use primitive_shared::types::{block_kind, BlockId, BLOCK_AIR, BLOCK_DRY_GRASS, BLOCK_PLANTER, BLOCK_TALL_GRASS};

use crate::logic::anticheat::Verdict;
use crate::net::players::PlayerHandle;
use crate::Context;

/// How much of a careful dig's time a finish may come short by and still be
/// taken: a fifth.
///
/// **Slack for the wire, not for the player.** The start and the finish each
/// cross a socket, and a finish that left the moment the bar filled can reach
/// the server a frame or two nearer its start than it left it. A well made
/// tool shaves a few per cent off the time as well (`quality::speed_scale`).
/// A fifth covers both with room, and a client that sends the finish on the
/// first frame is still refused by four fifths of the wait.
pub const UPROOT_SLACK: f32 = 0.8;

/// Writes `id` at `at`, and tells everything that has to hear about it.
fn write(ctx: &Arc<Context>, at: (i32, i32, i32), id: BlockId) -> bool {
    if !ctx.world.set_block(at.0, at.1, at.2, id) {
        return false;
    }
    told(ctx, at, id);
    true
}

/// `write`, but only over `was` (`World::replace_block`): for a cell whose
/// change pays somebody. An uproot read the plant and later wrote air over
/// whatever was there; two uproots of one plant in the same instant both put
/// it in a pack.
fn replace(ctx: &Arc<Context>, at: (i32, i32, i32), was: BlockId, id: BlockId) -> bool {
    if !ctx.world.replace_block(at.0, at.1, at.2, was, id) {
        return false;
    }
    told(ctx, at, id);
    true
}

/// What every write here ends with: the counters, the falling sand, the
/// mechanics and the players who can see the cell.
fn told(ctx: &Arc<Context>, at: (i32, i32, i32), id: BlockId) {
    ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
    {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        sim.on_block_changed(at.0, at.1, at.2);
    }
    crate::notify_mechanics(ctx, at.0, at.1, at.2);
    crate::broadcast_block(ctx, at, id);
}

/// What a mow at `at` gives the mower holding `held`: a handful of cut grass
/// out of the face they worked, and a swing of wear off the knife that cut it
/// (`garden::mowing_yield`). Nothing, and no wear, to a bare hand.
pub(crate) fn mowed_by(
    ctx: &Arc<Context>,
    handle: &Arc<PlayerHandle>,
    at: (i32, i32, i32),
    face: (i8, i8, i8),
    held: Option<BlockId>,
) {
    let Some((cut, count)) = garden::mowing_yield(held) else {
        return;
    };
    let out = (
        at.0 as f32 + 0.5 + f32::from(face.0) * 0.7,
        at.1 as f32 + 0.5 + f32::from(face.1) * 0.7,
        at.2 as f32 + 0.5 + f32::from(face.2) * 0.7,
    );
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
        cut,
        count,
        primitive_shared::geometry::wide(out),
        (0.0, 0.0, 0.0),
        None,
        Instant::now(),
    );
    let (wear, was_holding, slot) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        let was_holding = state.inventory.block_in(slot).unwrap_or(0);
        let wear = state.inventory.wear_tool(slot);
        state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
        (wear, was_holding, slot)
    };
    match wear {
        primitive_shared::inventory::Wear::None => {}
        primitive_shared::inventory::Wear::Worn => crate::send_inventory(handle),
        primitive_shared::inventory::Wear::Broke => {
            crate::send_inventory(handle);
            handle.send(ServerMessage::Notice { what: Notice::ToolBroke });
            crate::tool_broke(ctx, handle.id, was_holding, slot);
        }
    }
}

/// Is this a tuft of grass, whose going takes the grass off the turf it
/// stood in? The meadow's tuft, the dry country's, and the ten wild grasses.
pub(crate) fn is_a_tuft(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_TALL_GRASS | BLOCK_DRY_GRASS) || primitive_shared::ground::is_grass(id)
}

/// **A tuft pulled up takes the grass round its root with it**: the turf
/// under the cell `plant` stood in is left mown (`garden::mown`).
///
/// Why: the low blades are drawn in the cells between the tufts and never in
/// a tuft's own (`engine::meadow`), so a tuft pulled out of a meadow used to
/// leave a hole that the blades then filled -- pulling the grass made more
/// grass. Mown, the cell is stubble until the turf grows back, which is what
/// a pulled tuft leaves.
pub(crate) fn mow_under(ctx: &Arc<Context>, plant: (i32, i32, i32)) {
    let below = (plant.0, plant.1 - 1, plant.2);
    let Some(ground) = ctx.world.cached_block(below.0, below.1, below.2) else {
        return;
    };
    if let Some(cut) = garden::mown(ground) {
        write(ctx, below, cut);
    }
}

/// **A careful dig, started or finished** (`ClientMessage::Uproot`).
///
/// Started: the cell and the moment are remembered, and nothing else happens
/// -- the plant is in the ground until the finish.
///
/// Finished: the reach and the rate every edit passes, the tool rule, the
/// time (at least [`UPROOT_SLACK`] of `garden::uproot_seconds` since the start
/// at this same cell), and the plugin's break hook. Then what comes up goes
/// into the pack -- a plant at its first stage out of the ground, or a pot with
/// its plant and its earth's fertility in the stack's word -- and the cells it
/// came out of are air. A pack with no room drops it at the player's feet
/// rather than refusing: the plant is already out of the ground.
///
/// Anything refused puts the cell back on the client's screen, which is still
/// showing the plant there because the client predicts nothing of a dig.
pub(crate) fn uproot(ctx: &Arc<Context>, handle: &Arc<PlayerHandle>, at: (i32, i32, i32), finish: bool) {
    let put_back = |block: BlockId| {
        handle.send(ServerMessage::BlockUpdate(BlockChange {
            global_x: at.0,
            global_y: at.1,
            global_z: at.2,
            block_id: block,
        }));
    };
    let Some(target) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    let above = ctx.world.cached_block(at.0, at.1 + 1, at.2).unwrap_or(BLOCK_AIR);
    if !finish {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.uprooting = garden::uproots(target, above).then(|| (at, Instant::now()));
        return;
    }
    let (verdict, began, held) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let verdict = state.anticheat.check_block_edit(at.0, at.1, at.2, BLOCK_AIR);
        let began = state.uprooting.take();
        let held = state.inventory.block_in(state.selected_slot);
        (verdict, began, held)
    };
    match verdict {
        Verdict::Allow => {}
        Verdict::Reject { reason, .. } => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            eprintln!("[anticheat] {} dig refused: {reason}", handle.id);
            handle.send(ServerMessage::Notice { what: Notice::EditPutBack });
            return put_back(target);
        }
        Verdict::Kick(reason) => {
            ctx.metrics.anticheat_flags.fetch_add(1, Ordering::Relaxed);
            handle.request_kick(primitive_shared::protocol::DisconnectReason::AntiCheat(reason));
            return;
        }
    }
    let Some(seconds) = garden::uproot_seconds(target, above, held) else {
        return put_back(target);
    };
    if !primitive_shared::types::is_breakable_with(target, held) {
        handle.send(ServerMessage::Notice { what: Notice::NeedBetterTool });
        return put_back(target);
    }
    let waited = match began {
        Some((cell, when)) if cell == at => when.elapsed().as_secs_f32(),
        _ => 0.0,
    };
    if waited < seconds * UPROOT_SLACK {
        return put_back(target);
    }
    if !crate::fire_plugin_hook(
        ctx,
        "on_block_break",
        vec![
            crate::logic::plugins::Value::Int(handle.id as i64),
            crate::logic::plugins::Value::Int(i64::from(at.0)),
            crate::logic::plugins::Value::Int(i64::from(at.1)),
            crate::logic::plugins::Value::Int(i64::from(at.2)),
        ],
        Some(vec![at]),
    ) {
        handle.send(ServerMessage::Notice { what: Notice::PluginRefused });
        return put_back(target);
    }

    let lifted = if block_kind(target) == BLOCK_PLANTER {
        // The plant first, so the pot going does not knock it over and drop
        // it as a harvest (`collapse`).
        let over = (at.0, at.1 + 1, at.2);
        if !replace(ctx, over, above, BLOCK_AIR) {
            return put_back(ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(target));
        }
        if !replace(ctx, at, target, BLOCK_AIR) {
            // The pot went to somebody else's hands first; the plant goes
            // back over it if nothing has taken its cell since.
            replace(ctx, over, BLOCK_AIR, above);
            return put_back(ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(target));
        }
        garden::potted(above, garden::fertility(target))
    } else {
        let Some(dug) = garden::rooted(target) else {
            return put_back(target);
        };
        let snow = primitive_shared::drift::left_behind(target, |x,y,z| {
            ctx.world.cached_block(at.0+x, at.1+y, at.2+z).unwrap_or(BLOCK_AIR)
        });
        if !replace(ctx, at, target, snow) {
            return put_back(ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(target));
        }
        // **The clod comes out of the turf**, and leaves it mown -- the
        // grass round the root went with it. A flower lifted out of a pot
        // leaves the pot's earth as it was.
        mow_under(ctx, at);
        primitive_shared::inventory::Stack::new(dug, 1)
    };

    let spilled = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.last_edit = Some(Instant::now());
        let left = state.inventory.add_worn(lifted.block, lifted.count, lifted.damage);
        state.inventory_dirty = true;
        left
    };
    if spilled > 0 {
        let centre = (at.0 as f32 + 0.5, at.1 as f32 + 0.2, at.2 as f32 + 0.5);
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn_worn(
            lifted.block,
            spilled,
            lifted.damage,
            primitive_shared::geometry::wide(centre),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
    crate::send_inventory(handle);
    crate::refresh_carried_weight(handle);
}

/// **Feed a pot** with what is in the hand (`garden::dose`), aimed at the pot
/// or at the plant standing in it. Answers whether this was a feeding at all,
/// so `use_block` knows to stop asking.
pub(crate) fn feed_pot(
    ctx: &Arc<Context>,
    handle: &Arc<PlayerHandle>,
    at: (i32, i32, i32),
    aimed: BlockId,
    held: Option<BlockId>,
) -> bool {
    let Some(doses) = held.and_then(garden::dose) else {
        return false;
    };
    // The pot, or the pot under the plant the player is looking at: a pot
    // with a bush in it is mostly bush from where anybody stands.
    let (pot_at, pot) = if block_kind(aimed) == BLOCK_PLANTER {
        (at, aimed)
    } else {
        let below = (at.0, at.1 - 1, at.2);
        match ctx.world.cached_block(below.0, below.1, below.2) {
            Some(pot) if block_kind(pot) == BLOCK_PLANTER => (below, pot),
            _ => return false,
        }
    };
    let Some(fed) = garden::fed(pot, doses) else {
        handle.send(ServerMessage::Notice { what: Notice::PotTakesNoMore });
        return true;
    };
    if !write(ctx, pot_at, fed) {
        return true;
    }
    crate::spend_held(ctx, handle);
    let what = if garden::is_overfed(garden::fertility(fed)) { Notice::PotOverfed } else { Notice::PotFed };
    handle.send(ServerMessage::Notice { what });
    true
}

/// The pot the plant at `plant` stands in, if it stands in one.
fn pot_under(ctx: &Arc<Context>, plant: (i32, i32, i32)) -> Option<((i32, i32, i32), BlockId)> {
    let below = (plant.0, plant.1 - 1, plant.2);
    let pot = ctx.world.cached_block(below.0, below.1, below.2)?;
    (block_kind(pot) == BLOCK_PLANTER).then_some((below, pot))
}

/// **What a pot's earth does to a harvest out of it**: `count` of what the
/// plant at `plant` gives, as a pot at its fertility makes it
/// (`garden::harvest`). Asks and changes nothing: the dose the harvest costs
/// is [`spend_pot`], taken once the harvest has actually gone somewhere.
/// Anything not standing in a pot comes back as it was.
pub(crate) fn pot_yield(ctx: &Arc<Context>, plant: (i32, i32, i32), count: u32) -> u32 {
    match pot_under(ctx, plant) {
        Some((_, pot)) => garden::harvest(garden::fertility(pot), count),
        None => count,
    }
}

/// **A harvest takes a dose out of the pot it grew in**
/// (`garden::after_harvest`): how a fed pot comes to want feeding again, and
/// how an overfed one comes back to good by being cropped.
pub(crate) fn spend_pot(ctx: &Arc<Context>, plant: (i32, i32, i32)) {
    if let Some((at, pot)) = pot_under(ctx, plant) {
        if garden::fertility(pot) > 0 {
            write(ctx, at, garden::after_harvest(pot));
        }
    }
}
