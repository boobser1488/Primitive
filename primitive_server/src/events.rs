//! Events for whoever extends the server: native mods and scripted plugins.
//!
//! Every event goes through here so that the two extension points cannot
//! become two lists that slowly stop agreeing about when a block breaks.
//! `notify_mods!` is a macro for the reason written on it -- a build without
//! the `mods` feature has no `primitive_modapi` types to name -- and the
//! `pub(crate) use` beside it is what lets every other module call it by
//! path rather than depend on where in the crate it was declared.
//!
//! The plugin half (`fire_plugin_hook`, the view it hands a script, the
//! forms a plugin shows) and the chunk decorators mods install at startup
//! live here too: they are the same boundary, crossed the other way.

use crate::*;

// ---- one place events happen ----
//
// There are two extension points -- scripted plugins and native mods --
// and they must not become two lists of events that gradually stop
// agreeing about when a block is broken. So every event goes through
// `fire_event`, which fires both, and `fire_plugin_hook` is what it
// calls for the script half.
//
// The order is plugins first, then mods, and it is arbitrary but fixed:
// what matters is that it is the same order every time, so a veto from
// one and an effect from the other compose the same way on every server.

/// Hands an event to the native mods, if this build has any.
///
/// **A macro rather than a function**, and for one reason: in a build
/// without the `mods` feature the `primitive_modapi` types do not
/// exist, so a function signature that mentioned them could not be
/// written at all. The other arm expands to `true` and never looks at
/// its arguments, so a client's embedded server compiles with no
/// mod API, no `libloading`, and no call sites to edit.
///
/// **No `Context` lock may be held across this.** A mod's handler is
/// allowed to call straight back into the host -- that is what the API
/// is for -- and a handler that asks for a block while the caller holds
/// the world lock is a deadlock in somebody else's code that looks like
/// a hang in ours. See `logic::mods`.
///
/// Expands to `false` if any mod cancelled, on the same convention the
/// plugins use.
///
/// The `wants` check comes first and is the point of the macro's shape:
/// building an `EventData` means borrowing strings and reading state,
/// and none of it should happen for an event nobody subscribed to. The
/// body that builds one is only evaluated if somebody is listening.
#[cfg(feature = "mods")]
macro_rules! notify_mods {
    ($ctx:expr, $event:expr, $data:expr) => {{
        let ctx = $ctx;
        let event = $event;
        let listening = ctx
            .mods
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .wants(event);
        if listening {
            let data = $data;
            // Through the free function, which holds no lock while a mod
            // runs. See `logic::mods` -- this was a method taking
            // `&mut self`, and a method is by construction a lock held
            // across somebody else's code.
            matches!(
                crate::mods::dispatch(ctx, event, &data),
                primitive_modapi::HookResult::Continue
            )
        } else {
            true
        }
    }};
}

#[cfg(not(feature = "mods"))]
#[allow(unused_macros)] // there is nothing to notify in this build
macro_rules! notify_mods {
    ($ctx:expr, $event:expr, $data:expr) => {
        true
    };
}

#[allow(unused_imports)] // ...and so nothing uses it either
pub(crate) use notify_mods;

// ---- the events that have no scripted-plugin counterpart ----
//
// `fire_plugin_hook` above is the path for the events both extension
// points see; these are the ones only a native mod can hear, and there
// is one function per event rather than a general "fire this" for two
// reasons.
//
// **A signature that does not mention `primitive_modapi`.** The client
// embeds this crate with the `mods` feature off, and in that build the
// contract's types do not exist at all -- so a call site that named
// `Event::PlayerHurt` could not be compiled out, it would fail to
// parse. Each of these takes plain numbers and hides the whole of that
// behind a `cfg`, which is why the call sites read the same in both
// builds.
//
// **A name that says what happened.** `notify(ctx, 14, data)` at a call
// site is a number somebody has to go and look up; `player_hurt(...)`
// is not. The cancellable ones return `bool`, and `false` means a mod
// said no -- the same convention `fire_plugin_hook` uses.
//
// None of these may be called with a lock held. That is the one rule of
// this whole subsystem (see `logic::mods`), and it is why every one of
// them is called from a statement of its own with the guard block
// already closed.

/// Builds an `EventData` and hands it to whoever subscribed.
///
/// The one place the contract's types are named. Everything above it
/// takes plain numbers.
#[cfg(feature = "mods")]
pub(crate) fn notify_native(
    ctx: &Arc<Context>,
    event: primitive_modapi::Event,
    data: primitive_modapi::EventData,
) -> bool {
    notify_mods!(ctx, event, data)
}

/// A `BlockPos` from the tuples the rest of this file uses.
#[cfg(feature = "mods")]
pub(crate) fn cell(pos: (i32, i32, i32)) -> primitive_modapi::BlockPos {
    primitive_modapi::BlockPos {
        x: pos.0,
        y: pos.1,
        z: pos.2,
    }
}

/// A blow is about to land on a player. `false` means a mod refused it.
pub(crate) fn player_hurt(
    ctx: &Arc<Context>,
    player: PlayerId,
    damage: f32,
    cause: &str,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            float: damage,
            text: primitive_modapi::Str::borrow(cause),
            ..Default::default()
        };
        if !notify_native(ctx, primitive_modapi::Event::PlayerHurt, data) {
            return false;
        }
    }
    // The rules hear the blow the mods let through, from this same call --
    // in every build, so outside the `cfg` above.
    game::rules::hurt(ctx, player, damage, cause);
    true
}

/// Health went back up, by however much.
pub(crate) fn player_healed(ctx: &Arc<Context>, player: PlayerId, amount: f32) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            float: amount,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::PlayerHealed, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, amount);
}

/// Somebody is about to eat something. `false` means a mod refused.
pub(crate) fn player_ate(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    slot: usize,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            slot: slot as u32,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::PlayerAte, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, block, slot);
        true
    }
}

/// A head went under, or came back up.
pub(crate) fn player_water_line(
    ctx: &Arc<Context>,
    player: PlayerId,
    at: (i32, i32, i32),
    entered: bool,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            pos: cell(at),
            ..Default::default()
        };
        let event = if entered {
            primitive_modapi::Event::PlayerEnteredWater
        } else {
            primitive_modapi::Event::PlayerLeftWater
        };
        let _ = notify_native(ctx, event, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, at, entered);
}

/// The selected hotbar slot moved.
pub(crate) fn held_slot_changed(
    ctx: &Arc<Context>,
    player: PlayerId,
    slot: usize,
    block: Option<primitive_shared::types::BlockId>,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            slot: slot as u32,
            block: block.unwrap_or(0),
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::HeldSlotChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, slot, block);
}

/// A tree is about to come down. `false` means a mod refused, and it
/// stays standing.
pub(crate) fn tree_felled(
    ctx: &Arc<Context>,
    player: PlayerId,
    at: (i32, i32, i32),
    cells: u32,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            pos: cell(at),
            count: cells,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::TreeFelled, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, at, cells);
        true
    }
}

pub(crate) fn item_picked_up(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    count: u32,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            count,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::ItemPickedUp, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, block, count);
}

/// A stack is about to be thrown down. `false` means a mod refused.
pub(crate) fn item_dropped(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    count: u32,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            count,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::ItemDropped, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, block, count);
        true
    }
}

/// A tool wore out in somebody's hands.
pub(crate) fn tool_broke(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    slot: usize,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            slot: slot as u32,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::ToolBroke, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, block, slot);
}

/// Somebody is opening a container. `false` means a mod refused, which
/// is a lock.
pub(crate) fn container_opened(
    ctx: &Arc<Context>,
    player: PlayerId,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            pos: cell(at),
            block,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::ContainerOpened, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, at, block);
        true
    }
}

/// ...and closed it, or was made to.
pub(crate) fn container_closed(ctx: &Arc<Context>, player: PlayerId, at: (i32, i32, i32)) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            pos: cell(at),
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::ContainerClosed, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, at);
}

/// A hearth finished a batch.
pub(crate) fn smelting_finished(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            pos: cell(at),
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::SmeltingFinished, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, at);
}

/// Something grew.
pub(crate) fn growth_step(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            pos: cell(at),
            block,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::GrowthStep, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, at, block);
}

/// A fire went out -- burnt through, put out, or broken.
pub(crate) fn fire_died(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            pos: cell(at),
            block: ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(0),
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::FireDied, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, at);
}

/// Anything at all changed a cell.
///
/// **The one event that is fired from four places rather than one**, and
/// they are the four places a block change is announced to clients:
/// `broadcast_block`, `broadcast_changes`, the player's own edit, and
/// the mod API's. Routing them all through the two `broadcast_*`
/// functions is what keeps that four down to two -- see those.
pub(crate) fn block_changed(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            pos: cell(at),
            block,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::BlockChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, at, block);
}

/// A craft is about to run. `false` means a mod refused, which is how a
/// recipe is taken out of the game.
pub(crate) fn item_crafted(
    ctx: &Arc<Context>,
    player: PlayerId,
    index: usize,
    block: primitive_shared::types::BlockId,
    count: u32,
) -> bool {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            count,
            value: index as i64,
            ..Default::default()
        };
        notify_native(ctx, primitive_modapi::Event::ItemCrafted, data)
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = (ctx, player, index, block, count);
        true
    }
}

/// A garment went on or came off.
pub(crate) fn equipment_changed(
    ctx: &Arc<Context>,
    player: PlayerId,
    block: primitive_shared::types::BlockId,
    slot: primitive_shared::equipment::Slot,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            player,
            block,
            slot: slot as u32,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::EquipmentChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, player, block, slot);
}

/// The sky changed its mind.
pub(crate) fn weather_changed(
    ctx: &Arc<Context>,
    weather: primitive_shared::weather::Weather,
) {
    #[cfg(feature = "mods")]
    {
        use primitive_shared::weather::Weather as W;
        // The contract's own discriminant rather than the game's: an
        // enum's numbering is not a stable thing to promise across a
        // compiler version, which is the whole reason
        // `primitive_modapi::Weather` exists as a separate type.
        let data = primitive_modapi::EventData {
            value: match weather {
                W::Clear => primitive_modapi::Weather::Clear,
                W::Rain => primitive_modapi::Weather::Rain,
                W::Storm => primitive_modapi::Weather::Storm,
            } as i64,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::WeatherChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, weather);
}

/// Somebody moved the sun. Not fired for time merely passing -- see
/// `Event::TimeChanged`.
pub(crate) fn time_changed(ctx: &Arc<Context>, time_of_day: f32) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            float: time_of_day,
            ..Default::default()
        };
        let _ = notify_native(ctx, primitive_modapi::Event::TimeChanged, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, time_of_day);
}

/// Something that is not a player appeared or went away.
pub(crate) fn entity_appeared(
    ctx: &Arc<Context>,
    entity: u64,
    at: (f32, f32, f32),
    spawned: bool,
) {
    #[cfg(feature = "mods")]
    {
        let data = primitive_modapi::EventData {
            entity,
            pos: cell((
                at.0.floor() as i32,
                at.1.floor() as i32,
                at.2.floor() as i32,
            )),
            ..Default::default()
        };
        let event = if spawned {
            primitive_modapi::Event::EntitySpawned
        } else {
            primitive_modapi::Event::EntityRemoved
        };
        let _ = notify_native(ctx, event, data);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (ctx, entity, at, spawned);
}

/// Gives the world a way to reach the loaded mods when it makes a chunk.
///
/// **This is what makes `GenerationApi::register_decorator` a feature
/// rather than a list.** A mod could register a decorator from the first
/// version of the API and the host wrote it down and never called it:
/// terrain is made by `World::generate`, in a pool of worker threads
/// that hold an `Arc<World>` and nothing else, and there was no path
/// from there to the mod host at all.
///
/// The path is a closure, and it holds a **`Weak`** rather than an
/// `Arc`. The world is owned by the context, so a strong reference here
/// would be the context owning something that owns the context -- and
/// the leak that follows is not academic: the client starts and stops
/// one of these per singleplayer world, so a cycle means every world a
/// player visits stays in memory until the game is closed.
///
/// The upgrade failing is the ordinary shutdown case, not an error: the
/// generator pool is joined after the context is dropped, so a chunk
/// half-made at that moment simply arrives undecorated.
#[cfg(feature = "mods")]
pub(crate) fn install_chunk_decorators(ctx: &Arc<Context>) {
    let weak = Arc::downgrade(ctx);
    let world = Arc::clone(&ctx.world);
    world.set_decorator(Box::new(move |pos, seed, blocks| {
        let Some(ctx) = weak.upgrade() else { return };
        let pos = primitive_modapi::ChunkPos { x: pos.x, z: pos.z };
        mods::decorate(&ctx, pos, seed, blocks);
        // ...and then the event, from the same thread and after the
        // decorators, so a mod that only wants to *know* a chunk was
        // made does not have to register a decorator that does nothing.
        // Fired here rather than where the chunk is cached, because this
        // is the one place every chunk in the world passes through --
        // the pool, the fallback in `ChunkService::take`, and a reload
        // after eviction all end up in `World::generate`.
        let data = primitive_modapi::EventData {
            pos: primitive_modapi::BlockPos {
                x: pos.x,
                y: 0,
                z: pos.z,
            },
            ..Default::default()
        };
        let _ = notify_mods!(&ctx, primitive_modapi::Event::ChunkGenerated, data);
    }));
}

/// Builds the read-only world snapshot plugins see during a hook.
///
/// Assembled up front rather than letting scripts query live state:
/// a hook runs while the caller may already hold world or registry
/// locks, so a script reaching back into them could deadlock the tick
/// loop. `blocks` carries only the cells relevant to the event.
pub(crate) fn plugin_view(ctx: &Arc<Context>, blocks: Vec<(i32, i32, i32)>) -> plugins::HostView {
    let mut view = plugins::HostView {
        time_of_day: ctx.clock.time_of_day(),
        seed: ctx.world.seed(),
        tick: ctx.clock.tick(),
        players: Vec::new(),
        blocks: std::collections::HashMap::new(),
        pending: ctx.gate.names(),
        auth: Some(plugins::AuthView {
            credentials: Arc::clone(&ctx.credentials),
            gate: Arc::clone(&ctx.gate),
        }),
    };
    for handle in ctx.registry.handles() {
        let state = handle.player_state();
        view.players.push((
            handle.id,
            handle.username.clone(),
            (state.x as f32, state.y as f32, state.z as f32),
        ));
    }
    for (x, y, z) in blocks {
        if let Some(id) = ctx.world.cached_block(x, y, z) {
            view.blocks.insert((x, y, z), id);
        }
    }
    view
}

/// Everything an event is, in the vocabulary the mod API uses.
///
/// The bridge between the server's own hook names -- which are strings,
/// because that is what a Rhai script matches on -- and
/// `primitive_modapi::Event`, which is an integer because that is what
/// survives a C ABI. One function, so the day a hook is added there is
/// one place that has to learn about it rather than two.
///
/// `None` for a hook no native event corresponds to, which is not a
/// failure: the two extension points do not have to cover exactly the
/// same ground, and a plugin-only hook is simply one no mod hears.
#[cfg(feature = "mods")]
pub(crate) fn native_event(hook: &str) -> Option<primitive_modapi::Event> {
    use primitive_modapi::Event;
    Some(match hook {
        "on_load" => Event::ServerStarted,
        "on_tick" => Event::Tick,
        "on_join" => Event::PlayerJoined,
        "on_leave" => Event::PlayerLeft,
        "on_chat" => Event::PlayerChat,
        "on_death" => Event::PlayerDied,
        "on_block_place" => Event::BlockPlace,
        "on_block_break" => Event::BlockBreak,
        "on_command" => Event::Command,
        "on_craft" => Event::ItemCrafted,
        "on_hide_cured" => Event::HideCured,
        "on_drink" => Event::PlayerDrank,
        "on_equip" => Event::EquipmentChanged,
        "on_weather" => Event::WeatherChanged,
        _ => return None,
    })
}

/// Turns a hook's arguments into the flat payload a native mod reads.
///
/// The argument lists are positional and were designed for scripts, so
/// this is where the positions are given names. It is deliberately
/// forgiving: a hook called with fewer arguments than a variant usually
/// carries leaves the rest at zero rather than refusing, because the
/// alternative is that adding an argument to a plugin hook silently
/// breaks every mod listening to it.
#[cfg(feature = "mods")]
/// A hook's list-valued argument, joined, so a native mod can be handed
/// one.
///
/// **Built by the caller and lent in**, which is the whole reason it is
/// a separate function. `Str` is a pointer and a length that must stay
/// valid for the length of the call; a `String` built inside
/// `native_payload` would be dropped as that function returned, and the
/// mod would read freed memory.
///
/// It was left out entirely rather than solved, and the cost was
/// invisible: `EventData::args` was documented as "space-joined" and was
/// *always empty* for every mod on every server. A mod adding `/home`
/// got the command and never its arguments -- see `mods/flight`, whose
/// `/fly 20` could not have worked outside its own test.
#[cfg(feature = "mods")]
pub(crate) fn native_args(args: &[plugins::Value]) -> String {
    args.iter()
        .find_map(|value| match value {
            plugins::Value::List(items) => Some(items),
            _ => None,
        })
        .map(|items| {
            items
                .iter()
                .filter_map(|item| match item {
                    plugins::Value::Text(text) => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<&str>>()
                .join(" ")
        })
        .unwrap_or_default()
}

#[cfg(feature = "mods")]
pub(crate) fn native_payload(
    event: primitive_modapi::Event,
    args: &[plugins::Value],
    blocks: &[(i32, i32, i32)],
    joined: &str,
) -> primitive_modapi::EventData {
    use primitive_modapi::{BlockPos, Event, EventData, Str};

    let int = |n: usize| match args.get(n) {
        Some(plugins::Value::Int(v)) => *v,
        _ => 0,
    };
    let text = |n: usize| match args.get(n) {
        Some(plugins::Value::Text(v)) => Str::borrow(v.as_str()),
        _ => Str::EMPTY,
    };
    let mut data = EventData::default();
    if let Some(&(x, y, z)) = blocks.first() {
        data.pos = BlockPos { x, y, z };
    }
    match event {
        Event::Tick => data.tick = int(0).max(0) as u64,
        Event::PlayerDrank => {
            data.player = int(0).max(0) as u64;
        }
        // **The name comes with them, and it used to be dropped here.**
        //
        // `Event::PlayerJoined` has said "`player`, `text`" since 1.0,
        // the hook has been fired with the username as its second
        // argument since 1.0, and this arm read only the first -- so
        // every mod that greeted somebody by name greeted an empty
        // string. Nothing failed, nothing was logged, and it stayed
        // that way until an example mod written to try the boundary
        // said hello to nobody. That is the whole argument for having
        // examples on the far side of an API.
        Event::PlayerJoined | Event::PlayerLeft | Event::PlayerChat | Event::PlayerDied => {
            data.player = int(0).max(0) as u64;
            data.text = text(1);
        }
        Event::BlockPlace => {
            data.player = int(0).max(0) as u64;
            data.pos = BlockPos {
                x: int(1) as i32,
                y: int(2) as i32,
                z: int(3) as i32,
            };
            data.block = int(4).clamp(0, u16::MAX as i64) as u16;
        }
        Event::BlockBreak => {
            data.player = int(0).max(0) as u64;
            data.pos = BlockPos {
                x: int(1) as i32,
                y: int(2) as i32,
                z: int(3) as i32,
            };
        }
        Event::HideCured => {
            data.pos = BlockPos {
                x: int(0) as i32,
                y: int(1) as i32,
                z: int(2) as i32,
            };
        }
        Event::ItemCrafted | Event::EquipmentChanged => {
            data.player = int(0).max(0) as u64;
            data.block = int(1).clamp(0, u16::MAX as i64) as u16;
            data.count = int(2).clamp(0, u32::MAX as i64) as u32;
        }
        Event::Command => {
            data.player = int(0).max(0) as u64;
            data.text = text(1);
            data.args = Str::borrow(joined);
        }
        Event::WeatherChanged => data.value = int(0),
        _ => {}
    }
    data
}

/// Puts a window (or its change, or its closing) on a player's screen,
/// wherever the player is -- in the world, or at the door -- after their
/// own slot has said yes. A refusal is the plugin's mistake and goes in
/// its log; an empty refusal is a close of a window that was not open,
/// which is nobody's mistake and says nothing.
pub(crate) fn send_form(
    ctx: &Arc<Context>,
    player: PlayerId,
    act: impl FnOnce(&mut net::gate::FormSlot) -> Result<ServerMessage, String>,
) {
    let outcome = if let Some(handle) = ctx.registry.get(player) {
        let result = act(&mut handle.form.lock().unwrap_or_else(|e| e.into_inner()));
        result.map(|message| {
            handle.send(message);
        })
    } else if let Some(pending) = ctx.gate.get(player) {
        let result = act(&mut pending.form.lock().unwrap_or_else(|e| e.into_inner()));
        result.map(|message| pending.tell(net::gate::Word::Send(message)))
    } else {
        Ok(())
    };
    if let Err(problem) = outcome {
        if !problem.is_empty() {
            say!(ctx.admin.log, "[plugins] a window for player {player} was refused: {problem}");
        }
    }
}

/// Runs a hook and applies whatever the plugins asked for.
///
/// Returns false if any plugin vetoed the action (only meaningful for
/// the cancellable hooks).
pub(crate) fn fire_plugin_hook(
    ctx: &Arc<Context>,
    hook: &str,
    args: Vec<plugins::Value>,
    blocks: Option<Vec<(i32, i32, i32)>>,
) -> bool {
    let cells = blocks.unwrap_or_default();

    // **The native half, first and separately.** Both extension points
    // see every event, in a fixed order, and a veto from either is a
    // veto -- which is what makes a protection mod and a protection
    // plugin compose rather than race.
    //
    // Fired before the scripts rather than after for no reason beyond
    // needing to be one or the other; what matters is that it is the
    // same order on every server.
    #[allow(unused_mut)] // only the `mods` build ever assigns to it
    let mut allowed_by_mods = true;
    #[cfg(feature = "mods")]
    if let Some(event) = native_event(hook) {
        // Joined out here so it outlives the `Str` that borrows it --
        // see `native_args`. Built whether or not anybody is listening,
        // which costs one allocation on the commands nobody handles and
        // is the price of not writing a lifetime into a `#[repr(C)]`
        // struct.
        let joined = native_args(&args);
        allowed_by_mods =
            notify_mods!(ctx, event, native_payload(event, &args, &cells, &joined));
    }
    // **The owner's rules, from the same place and after the mods**
    // (`game::rules::hook`), and only if no mod said no: a chat line a
    // mute mod swallowed is not a line a rule should hear, and a command
    // a mod already answered is not one a rule should answer twice. In
    // every build, the phone's included -- unlike the mods, a rule is part
    // of the game.
    let allowed_so_far = allowed_by_mods && game::rules::hook(ctx, hook, &args);

    let view = plugin_view(ctx, cells);
    let (allowed, effects) = {
        let mut host = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner());
        if host.active_count() == 0 {
            return allowed_so_far;
        }
        host.fire(hook, args, &view)
    };

    for effect in effects {
        match effect {
            plugins::Effect::Broadcast(text) => {
                if ctx.options.logging {
                    say!(ctx.admin.log, "[plugins] {text}");
                }
                ctx.registry.broadcast(ServerMessage::Chat {
                    from: None,
                    username: "server".to_string(),
                    text,
                });
            }
            plugins::Effect::Tell { player, text } => {
                if let Some(handle) = ctx.registry.get(player) {
                    handle.send(ServerMessage::Chat {
                        from: None,
                        username: "server".to_string(),
                        text,
                    });
                }
            }
            plugins::Effect::Log { plugin, text } => {
                say!(ctx.admin.log, "[plugin:{plugin}] {text}");
            }
            plugins::Effect::SetBlock { x, y, z, block } => {
                if ctx.world.set_block(x, y, z, block) {
                    let (chunk_pos, _, _) = ChunkPos::from_global(x, z);
                    let change = BlockChange {
                        global_x: x,
                        global_y: y,
                        global_z: z,
                        block_id: as_written(ctx, (x, y, z), block),
                    };
                    for subscriber in ctx.registry.subscribers(chunk_pos) {
                        subscriber.send(ServerMessage::BlockUpdate(change));
                    }
                    // The falling blocks' lock let go before the mechanics
                    // are told: `notify_mechanics` takes the upheaval's, and
                    // the upheaval's look holds its own and then this one
                    // (`Context::upheaval`). Held across the call, a plugin
                    // setting a block from a connection's task and the tick
                    // looking at the ground waited on each other for ever.
                    {
                        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                        sim.on_block_changed(x, y, z);
                    }
                    notify_mechanics(ctx, x, y, z);
                }
            }
            plugins::Effect::Kick { player, reason } => {
                if let Some(handle) = ctx.registry.get(player) {
                    handle.request_kick(DisconnectReason::Other(reason));
                    ctx.metrics.kicks.fetch_add(1, Ordering::Relaxed);
                } else if let Some(pending) = ctx.gate.get(player) {
                    // At the door: shown out with the plugin's words, which
                    // is the "wrong password, goodbye" a login plugin says.
                    pending.tell(net::gate::Word::Refuse(DisconnectReason::Other(reason)));
                }
            }
            plugins::Effect::SetSkin { player, skin } => {
                if let Some(handle) = ctx.registry.get(player) {
                    handle.state.lock().unwrap_or_else(|e| e.into_inner()).skin = skin;
                }
            }
            plugins::Effect::ShutOut { player, wait_secs } => {
                if let Some(pending) = ctx.gate.get(player) {
                    pending.tell(net::gate::Word::Refuse(DisconnectReason::TooManyAttempts {
                        wait_secs,
                    }));
                }
            }
            plugins::Effect::Password { player, job, then } => {
                // Here, after the plugins' lock is let go, and not in the
                // script: see `plugins::PasswordJob`.
                logic::password_jobs::begin(ctx, player, job, then);
            }
            plugins::Effect::MarkVerified { player } => {
                // Somebody already in the world is already let in; the word
                // means something only at the door.
                if let Some(pending) = ctx.gate.get(player) {
                    pending.tell(net::gate::Word::Verified);
                }
            }
            plugins::Effect::OpenForm { player, id, title, elements } => {
                send_form(ctx, player, |slot| slot.open(id, title, elements));
            }
            plugins::Effect::UpdateForm { player, id, elements } => {
                send_form(ctx, player, |slot| slot.update(id, elements));
            }
            plugins::Effect::CloseForm { player, id } => {
                send_form(ctx, player, |slot| slot.close(&id).ok_or_else(String::new));
            }
            plugins::Effect::Teleport { player, x, y, z } => {
                if let Some(handle) = ctx.registry.get(player) {
                    teleport(&handle, x, y, z, "moved by a plugin");
                }
            }

            plugins::Effect::SpawnFallingBlock { x, y, z, block } => {
                // Put the block in the world and poke the simulation at
                // it. Going through the same path a player edit takes
                // means it falls, lands and replicates by exactly the
                // rules everything else follows.
                if ctx.world.set_block(x, y, z, block) {
                    let (chunk_pos, _, _) = ChunkPos::from_global(x, z);
                    let change = BlockChange {
                        global_x: x,
                        global_y: y,
                        global_z: z,
                        block_id: as_written(ctx, (x, y, z), block),
                    };
                    for subscriber in ctx.registry.subscribers(chunk_pos) {
                        subscriber.send(ServerMessage::BlockUpdate(change));
                    }
                }
                // Let go first, for `SetBlock`'s reason just above.
                {
                    let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                    sim.on_block_changed(x, y, z);
                }
                notify_mechanics(ctx, x, y, z);
            }

            plugins::Effect::SetTime(t) => {
                ctx.clock.set_time_of_day(t);
                ctx.registry.broadcast(ctx.clock.sync());
            }
        }
    }

    allowed && allowed_so_far
}
