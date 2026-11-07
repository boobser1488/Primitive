//! The tick loop: the one place that touches every player at once.
//!
//! Twenty times a second it samples where everybody is, steps the world
//! (water, fire, growth, the animals, the weather, the year), and builds
//! each player's interest-filtered snapshot. `tick_loop` is one function
//! and long on purpose: the order of its phases is a decision -- what is
//! seen this tick and what waits for the next -- and splitting it across
//! files would hide the order the comments inside it argue for.
//!
//! Beside it: the schedule that paces it (`TickSchedule`), the footprints
//! it steps, the soil it asks growth about (`WorldSoil`), and the hooks
//! that set the year and the snow from the environment for a measurement
//! (`PRIMITIVE_SEASON_DAY`, `PRIMITIVE_SNOW_LAYERS`).

use crate::*;

/// When the next tick is due, kept on a grid of `period`s rather than
/// counted from whenever the last one happened to run.
///
/// **A dedicated server on a busy machine ran the world at three quarters
/// speed and said it was fine.** The night check put a compile on every
/// core and watched the server report 12.5 to 17 ticks a second with
/// `busy 0.0-0.3 ms` and `overruns 0` -- the same server on High priority
/// held 20. The work was never late; the *wake* was. The tick loop was a
/// `tokio::time::interval` with `MissedTickBehavior::Delay`, and Delay
/// treats a wake more than five milliseconds late as a missed tick and
/// starts the next period from *now*: every late wake was lost for good,
/// and a scheduler that hands the thread back 15 ms late every time turns
/// 50 ms ticks into 65 ms ones. The world is stepped by `tick_duration`
/// whatever the wall says, so growth, fire and animals all ran slow, and
/// snapshots reached clients at 15 Hz against the 20 promised in `Welcome`
/// -- which a client sees as every animal stuttering (the second symptom
/// `ask_for_a_finer_timer` describes, with a different cause).
///
/// So a late tick moves the *next* due time by one period from where it was
/// due, not from when it ran: a wake 15 ms late is followed by a tick 35 ms
/// later, and a hitch of half a second is followed by the ten ticks it
/// owed, back to back. **Up to `PAUSE_GAP` and no further**: a debt past it
/// is not a slow machine but a stopped process -- a laptop asleep, a phone
/// in a pocket, a debugger -- and is dropped, the grid starting again from
/// now. Catching up a night would be a day of simulation in a burst with
/// nobody there to see it.
///
/// Rejected, the two other behaviours tokio offers:
///
/// * **`Burst`** catches up everything, the night included, unless the
///   loop notices the gap and resets the interval -- the policy then lives
///   half in tokio and half here, and tokio's own five-millisecond "not
///   really late" allowance is a third rule nobody can see.
/// * **`Skip`** keeps the grid and so fixes small late wakes, but drops
///   every tick a hitch longer than a period swallowed: a machine that
///   stalls the server 120 ms twice a second is back at 16 Hz.
///
/// Written as a plain struct over `Instant`s so the arithmetic is tested
/// without a runtime or a wall (`tick_schedule_tests`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct TickSchedule {
    due: Instant,
    period: Duration,
}

impl TickSchedule {
    pub(crate) fn new(now: Instant, period: Duration) -> Self {
        Self { due: now + period, period }
    }

    /// When the next tick should run. In the past while there is a debt.
    pub(crate) fn due(&self) -> Instant {
        self.due
    }

    /// A tick was woken for at `now`: the next one is a period after this
    /// one was *due* -- or, if the loop is further behind than a pause,
    /// a period from now with the debt forgiven.
    pub(crate) fn woke(&mut self, now: Instant) {
        self.due += self.period;
        if now.saturating_duration_since(self.due) > PAUSE_GAP {
            self.due = now + self.period;
        }
    }
}

/// **A dedicated server asks for a little more of the processor than a
/// program the player started by hand.**
///
/// The schedule above makes up the ticks a busy machine delays; this makes
/// fewer of them late in the first place, so snapshots reach clients evenly
/// rather than in pairs. The night check's server held 20 ticks a second on
/// High priority under the same load that had it at 12.5 on Normal.
///
/// Above normal and not High: High is the class Task Manager warns about,
/// and a server that briefly wants a whole core (a burst of generation)
/// should not be able to take the desktop's input away to get it. Never
/// Realtime. **Only the standalone binary** -- the embedded server is a
/// task inside the game client's process, and raising the class there
/// would raise the renderer too, deciding something about the player's
/// machine nobody asked for. And the process rather than the tick loop's
/// thread, because the tick loop is a task on a multi-threaded runtime and
/// is run by whichever worker picks it up: no one thread is "the tick
/// thread" to raise.
#[cfg(windows)]
pub fn ask_for_a_dedicated_servers_share() {
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetPriorityClass(process: isize, class: u32) -> i32;
    }
    // SAFETY: the pseudo-handle of this process and a documented constant;
    // a refusal leaves the server at Normal, which it ran at before.
    let raised = unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) } != 0;
    if !raised {
        eprintln!("[server] the system kept this process at normal priority; ticks may be late under load");
    }
}

/// Elsewhere a raised priority is `nice` with a negative number, which an
/// ordinary user may not ask for; the schedule's catching up is the whole
/// answer there.
#[cfg(not(windows))]
pub fn ask_for_a_dedicated_servers_share() {}

/// Everything that measures a player by the wall, told the wall jumped.
fn forgive_the_pause(ctx: &Context, gap: Duration) {
    if ctx.options.logging {
        say!(ctx.admin.log, 
            "[server] {:.1} s passed between two ticks; the process was not running, and nobody is timed out for it",
            gap.as_secs_f32()
        );
    }
    for handle in ctx.registry.handles() {
        handle.forgive_pause();
    }
}

pub(crate) async fn tick_loop(ctx: Arc<Context>) {
    // Before the ticker is built, because it is the ticker this is for.
    ask_for_a_finer_timer();

    let tick_duration = ctx.settings.tick_duration();
    // On a grid, and caught up when late. See `TickSchedule` for the
    // 15-tick world this replaced.
    let mut schedule = TickSchedule::new(Instant::now(), tick_duration);

    let keepalive_every =
        ((ctx.settings.keepalive_interval_secs * ctx.settings.tick_rate_hz) as u64).max(1);
    let time_sync_every =
        ((primitive_shared::protocol::TIME_SYNC_SECONDS * ctx.settings.tick_rate_hz) as u64).max(1);
    let client_timeout = Duration::from_secs_f32(ctx.settings.client_timeout_secs);
    let radius = ctx.settings.interest_radius_blocks;

    // Reused every tick for every player. These were two fresh `Vec`s
    // per player per tick -- at 20 Hz and a full server, tens of
    // thousands of allocations a second for data that is serialised
    // and dropped immediately.
    let mut visible: Vec<PlayerState> = Vec::new();
    // Each player's own figure as last sent them (`ServerMessage::YourFigure`).
    let mut figures_sent: std::collections::HashMap<PlayerId, PlayerState> = std::collections::HashMap::new();
    let mut visible_entities: Vec<primitive_shared::protocol::EntityState> = Vec::new();
    /// Above this many blocks a second, a player is sprinting.
    ///
    /// Between a walk (5.5) and a sprint (8.8), so that neither a
    /// laggy update nor a player being carried downhill by their own
    /// momentum is billed as running. See `survival::Effort`.
    const SPRINT_THRESHOLD: f32 = 7.0;
    // Where each player was when hunger last billed them, so the
    // distance moved can be measured without a field on the player.
    //
    // A local rather than state on `PlayerRuntime`, because it is the
    // tick loop's own bookkeeping: nothing else in the server has any
    // business knowing where somebody was one tick ago, and a field
    // would invite something to.
    let mut billed_position: std::collections::HashMap<PlayerId, (f32, f32, f32)> =
        std::collections::HashMap::new();
    // On a server whose ticks are asked for (`TickPacer`), when each player
    // was last heard from and the tick that noticed it: the keepalive's
    // clock there. A local for the reason the one above is. See the
    // keepalive below.
    let mut heard_at_tick: std::collections::HashMap<PlayerId, (Instant, u64)> = std::collections::HashMap::new();
    // What the sky puts back into standing water. A local for the same
    // reason: it is a clock and a random number generator, it belongs to
    // the tick and nothing else in the server has any business reaching
    // for it. See `logic::water::Rainfall`.
    let mut rainfall = water::Rainfall::new();
    // ...and what the year does to standing water: the bay that closes in
    // the autumn and opens in the spring. A local for the rain's reason --
    // it is a clock and a random number generator, and it belongs to the
    // tick. See `logic::water::Frost`.
    let mut frost = water::Frost::for_world(u64::from(ctx.world.seed()));
    // ...and when the bodies standing on its ice were last weighed, once a
    // second (`logic::thin_ice`): a transform is not sent by a player who is
    // standing still, and a sheet that the cold has thinned under one is a
    // sheet they should fall through all the same.
    let mut since_weighed = 0.0f32;
    frost.reach_view(ctx.settings.view_distance_chunks);
    let mut snowfall = crate::logic::snowfall::Snowfall::new();
    snowfall.reach_view(ctx.settings.view_distance_chunks);
    // The ice under the eaves, a local for the snow's reason. See
    // `logic::icicles`.
    let mut icicles = crate::logic::icicles::Icicles::new();
    // Whether the sky is held wet for `PRIMITIVE_SNOW_LAYERS`' snowfall, so
    // it is handed back once, when the snow has grown (`hook_sky`).
    let mut hook_snowing = false;
    // The rain on the boards; a local for the snow's reason. See
    // `logic::weathering`.
    let mut weathering = crate::logic::weathering::Weathering::new();
    // The dry summer on the land, and the stage of it each player was last
    // told of; locals for the snow's reason. See `logic::drought`.
    let mut drought_land = crate::logic::drought::DroughtLand::new();
    let mut drought_told: std::collections::HashMap<PlayerId, primitive_shared::drought::Stage> =
        std::collections::HashMap::new();
    // The clock the world's food goes off by. A local for the same
    // reason again; see `logic::rot`.
    let mut rot = logic::rot::Rot::new();
    // Where the wind brings the tumbleweeds from (`logic::tumbleweeds`). A
    // local for the rain's reason: a random number generator that belongs to
    // the tick.
    let mut tumble_dice = logic::rng::Rng::from_clock();
    // ...and the boars' noses over the caches (`logic::caches`), the same.
    let mut cache_noses = logic::rng::Rng::from_clock();
    // ...and whether they were standing on something, which is the only
    // way the server can see a jump: a player who was on the ground, is
    // not now, and has gone *up* has jumped. Leaving a ledge is the same
    // transition without the rise, and it costs nothing, which is right
    // -- falling is not effort.
    let mut billed_grounded: std::collections::HashMap<PlayerId, bool> =
        std::collections::HashMap::new();
    // Whether the last `Entities` message sent to each player had
    // anything in it, so the *first* empty one is sent and the rest are
    // not. See the note at the send site.
    let mut sent_entities: std::collections::HashMap<PlayerId, bool> =
        std::collections::HashMap::new();
    // ...and whether each head was under water last tick, which is the
    // only way to turn a *state* the tick loop already computes into the
    // two *events* a mod can act on. A local for the same reason the
    // three above are: nothing else in the server has any business
    // knowing whether somebody was submerged one tick ago, and a field
    // on `PlayerRuntime` would invite something to.
    let mut was_submerged: std::collections::HashMap<PlayerId, bool> =
        std::collections::HashMap::new();
    // When the last tick ran, and whether the loop was held still since.
    // See `PAUSE_GAP`.
    let mut last_tick_at = Instant::now();
    let mut was_paused = false;
    // See `tick_split`: off unless `PRIMITIVE_TICK_SPLIT=1` asked.
    let mut split = crate::tick_split::TickSplit::new();

    loop {
        // Every background loop exits on shutdown rather than running
        // until the process does. That is invisible for the standalone
        // binary, whose shutdown *is* the process ending -- but the
        // client starts and stops a server for every singleplayer
        // session, and a tick loop per world left running would go on
        // ticking, saving and simulating for the rest of the game.
        // Whose clock the tick is on: the wall's, or the caller's. See
        // `TickPacer`.
        match &ctx.pacer {
            None => {
                let late = Duration::from_micros(ctx.late_wake_us.load(Ordering::Relaxed));
                let wake = tokio::time::Instant::from_std(schedule.due() + late);
                tokio::select! {
                    _ = tokio::time::sleep_until(wake) => schedule.woke(Instant::now()),
                    _ = ctx.shutdown_requested() => break,
                }
            }
            Some(pacer) => tokio::select! {
                permit = pacer.asked.acquire() => match permit {
                    // Taken for good: the count of ticks run is the
                    // answer, and handing the permit back would let the
                    // same ask be spent twice.
                    Ok(permit) => permit.forget(),
                    Err(_) => break,
                },
                _ = ctx.shutdown_requested() => break,
            },
        }
        // From here to the end of the iteration this tick is owed to
        // whoever asked for it, however the iteration ends.
        let _finish = ctx.pacer.as_ref().map(TickFinish);
        if let Some(stall) = ctx.stall.lock().unwrap_or_else(|e| e.into_inner()).take() {
            std::thread::sleep(stall);
        }
        // Held still: nothing is simulated, nobody is pinged or timed
        // out, and the clock does not move. See `Server::set_paused`.
        if ctx.paused.load(Ordering::Acquire) {
            was_paused = true;
            last_tick_at = Instant::now();
            continue;
        }
        // **The tick is one step of the game, and a save is taken between
        // steps** (`stores::Still`): a corpse filled from a pack, a kiln
        // emptied onto the ground, is never half in one store's picture and
        // half in another's. Let go at the end of the iteration, before the
        // next wait.
        let _one_step = ctx.still.enter();
        let started = Instant::now();
        let gap = started.saturating_duration_since(last_tick_at);
        last_tick_at = started;
        if was_paused || gap > PAUSE_GAP {
            was_paused = false;
            forgive_the_pause(&ctx, gap);
        }
        ctx.world.refresh_clock();
        let tick = ctx.clock.advance();
        ctx.metrics.ticks.fetch_add(1, Ordering::Relaxed);
        split.start(&ctx);

        // --- plugins ---
        // Once a second rather than every tick: a script that runs 20
        // times a second is a footgun for plugin authors, and nothing
        // a plugin does here needs tick precision.
        if tick.is_multiple_of((ctx.settings.tick_rate_hz as u64).max(1)) {
            fire_plugin_hook(&ctx, "on_tick", vec![crate::logic::plugins::Value::Int(tick as i64)], None);
        }
        // ...and the owner's rules that asked for every tick, which no
        // plugin may (see above). Nothing is held here; see `game::rules`.
        game::rules::tick(&ctx);
        // ...and the Rust mods that asked for every tick (`rustmod`). Native
        // code with the whole `Context` in its hands, and no lock held.
        for (_, on_tick) in &ctx.rust.tick {
            on_tick(&ctx, tick);
        }

        split.mark(&ctx, crate::tick_split::TickPhase::Hooks);
        // --- felled trees landing ---
        // On the tick their fall is over (`fall::landing_ticks`): the logs a
        // client has been drawing in the air are written where they came down.
        land_trees(&ctx, tick);

        split.mark(&ctx, crate::tick_split::TickPhase::Trees);
        // --- falling blocks ---
        // Every tick, with the real timestep: falling blocks are
        // entities now, so this integrates their motion rather than
        // teleporting them one cell at a time.
        step_cells(&ctx, tick, tick_duration.as_secs_f32());

        split.mark(&ctx, crate::tick_split::TickPhase::Cells);
        // --- the sky ---
        //
        // Before anything that reads it: the fires want to know whether
        // it is raining on them this tick rather than last one. Costs a
        // subtraction on every tick and a message a few times an hour.
        // The drought's calendar is the world's clock (`World::drought_at`),
        // and the sky is held dry for as long as a dry spell is over the
        // world (`Sky::set_dry_spell`) -- told before it steps, so the spell
        // that ends this tick breaks in a storm this tick.
        ctx.world.note_world_days(ctx.clock.world_days());
        let dry_spell = ctx.world.drought().sky_dry(ctx.clock.world_days());
        let raining = {
            let (changed, now) = {
                let mut sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
                sky.set_dry_spell(dry_spell);
                let changed = sky.step(tick_duration.as_secs_f32());
                // Read out of the same lock the step took, because the
                // rain below wants it and a second lock a tick for a
                // value that has just been computed is a lock a tick for
                // nothing.
                (changed, sky.weather())
            };
            if let Some(weather) = changed {
                ctx.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .set_weather(weather);
                // ...and the pits, which the rain puts out on the same
                // news.
                ctx.pits
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .set_weather(weather);
                weather_changed(&ctx, weather);
                let sync = ServerMessage::WeatherSync { weather };
                if let Some(frame) = players::frame(&sync) {
                    for handle in ctx.registry.handles() {
                        handle.send_frame(Arc::clone(&frame), &sync);
                    }
                }
                if ctx.options.logging {
                    say!(ctx.admin.log, "[weather] {}", weather.name());
                }
            }
            now.is_wet()
        };

        // Everyone currently connected, sampled once for the whole
        // tick.
        //
        // This used to be asked for separately by each pass that wanted
        // it -- the item pickup, the snapshots, the regeneration -- and
        // each ask copies the map into a fresh `Vec` of reference
        // counts. Three copies a tick is nothing at two players and
        // exactly the shape of thing that stops being nothing at two
        // hundred.
        let handles = ctx.registry.handles();

        split.mark(&ctx, crate::tick_split::TickPhase::Sky);
        // --- the rain, into whatever standing water it can find ---
        //
        // **The one thing in the game that makes water**, and the only
        // reason a world that has been played in for a month is not
        // drier than the one that was generated. Everything about how it
        // is bounded is in `logic::water::Rainfall`; what belongs here is
        // only that it needs to know where people are, which this file
        // knows and that one does not.
        //
        // The clock is asked first and the positions collected second,
        // so a dry sky costs a comparison and a wet one costs a lock per
        // player once every two seconds.
        // --- spilled water, soaking away ---
        //
        // Every tick and not on the rain's clock, because a spill's minute
        // and a half is counted in the ticks it stood; nothing but a length
        // check when nothing has been spilled, which is nearly always.
        {
            let dried = {
                let mut spills = ctx.spills.lock().unwrap_or_else(|e| e.into_inner());
                if spills.is_empty() {
                    Vec::new()
                } else {
                    spills.dry(&*ctx.world, tick_duration.as_secs_f32())
                }
            };
            let changes: Vec<BlockChange> = dried
                .into_iter()
                .map(|((x, y, z), block_id)| {
                    notify_mechanics(&ctx, x, y, z);
                    BlockChange { global_x: x, global_y: y, global_z: z, block_id }
                })
                .collect();
            broadcast_changes(&ctx, with_what_let_go(&ctx, changes));
        }

        if rainfall.due(tick_duration.as_secs_f32(), raining) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle
                        .state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32)
                            .clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            // **Told to the clients, every drop.** This used to say nothing
            // was broadcast because three eighths and four drew alike --
            // true once, and not since every eighth has been drawn at its
            // own height (`fluid::surface_height`). Most drops land in a
            // cell with nowhere to send the eighth (that is what the sky
            // asks of a cell, `Rainfall::standing`), so the flow never
            // writes it again either, and the client went on drawing the
            // pond an eighth lower than the server held it -- a player's
            // eyes on one surface and their collider and drowning on
            // another, in exactly the place it rains.
            let changes: Vec<BlockChange> = rainfall
                .fall(&*ctx.world, &around)
                .into_iter()
                .map(|((x, y, z), block_id)| {
                    // ...and the flow, or the water the sky just added
                    // sits there until something else nearby is disturbed.
                    notify_mechanics(&ctx, x, y, z);
                    BlockChange { global_x: x, global_y: y, global_z: z, block_id }
                })
                .collect();
            broadcast_changes(&ctx, changes);
        }

        // --- the year, into the water it can see ---
        //
        // Ice that forms in the autumn and opens in the spring. The
        // generator lays only the ice that never thaws
        // (`worldgen::freezes`); this is the rest of it, and the two used to
        // be one number -- which is why a northern lake was frozen solid in
        // a country whose thermometer read twenty degrees. Everything about
        // how it is bounded is in `logic::water::Frost`; what belongs here
        // is that it needs to know where people are and what day it is.
        //
        // The clock is asked first and the positions collected second, on
        // the rain's terms: a tick that is not due costs one comparison.
        if frost.due(tick_duration.as_secs_f32()) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            let world = Arc::clone(&ctx.world);
            let changes = frost.pass(
                &*ctx.world,
                &around,
                ctx.clock.world_days(),
                |x, y, z| world.climate_at(x, y, z).0,
                |z| world.latitude_degrees(z),
            );
            // **Broadcast, unlike the rain.** Water going from three eighths
            // to four draws identically and ice does not: a lid arriving is
            // a cell every client has to redraw. The flow simulation is told
            // as well, because water that has just been uncovered by a thaw
            // has to be looked at again -- it may have somewhere to go.
            for change in &changes {
                notify_mechanics(&ctx, change.global_x, change.global_y, change.global_z);
            }
            // A pad on water that has frozen is on ice, which holds it no more
            // than mud does (`types::floats_on_water`).
            broadcast_changes(&ctx, with_what_let_go(&ctx, changes));
        }

        // --- the bodies on the ice, once a second ---
        //
        // A player at rest sends no transform, so the weighing that
        // `net::connection` does for one that moves never reaches them; this
        // is the standing still of it. Everything it reads is the server's
        // own: where the body is, whether it is on the ground, what it carries.
        since_weighed += tick_duration.as_secs_f32();
        if since_weighed >= 1.0 {
            since_weighed = 0.0;
            for handle in &handles {
                let (feet, mass, standing) = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let carried = state.inventory.total_weight() + state.equipment.weight();
                    (state.position, primitive_shared::ice::BODY_KG + carried, state.on_ground && !state.flying)
                };
                if standing {
                    logic::thin_ice::weigh(&ctx, feet, mass, logic::thin_ice::Press::Standing);
                }
            }
        }

        // --- the snow, onto the ground it falls on ---
        //
        // A snowfall lays drifts round the players and a thaw takes them
        // back; everything about how is in `logic::snowfall`. Beside the
        // frost because it asks the frost's questions -- where people are,
        // what the climate and the season say -- and the rain's one besides.
        let code = ctx.snow_held.load(std::sync::atomic::Ordering::Relaxed);
        let grows = code != SNOW_NOT_HELD && code & SNOW_GROWS != 0;
        let held = (code != SNOW_NOT_HELD).then_some(code & !SNOW_GROWS);
        if snowfall.held() != held || snowfall.grows() != grows {
            match held {
                Some(depth) if grows => snowfall.grow_to_depth(depth),
                _ => snowfall.hold_depth(held),
            }
        }
        // **The hook's snow comes out of a snowing sky** (`grow_to_depth`):
        // held wet while it grows, so the client draws it falling and the
        // sky goes grey, and handed back to the weather once it has grown.
        let wanted = snowfall.still_growing();
        if wanted != hook_snowing {
            hook_snowing = wanted;
            hook_sky(&ctx, wanted);
        }
        if snowfall.due(tick_duration.as_secs_f32()) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            let world = Arc::clone(&ctx.world);
            let changes = snowfall.pass(
                &*ctx.world,
                &around,
                crate::logic::snowfall::Sky {
                    precipitating: raining,
                    // The sun on the snow: day, and nothing falling out of
                    // the sky between them.
                    sunny: !raining && !crate::logic::animals::is_night(ctx.clock.time_of_day()),
                },
                ctx.clock.world_days(),
                |x, y, z| world.climate_at(x, y, z).0,
                |z| world.latitude_degrees(z),
                |x, z| primitive_shared::season::deepest_snow(world.biome_at(x, z)),
            );
            for change in &changes {
                notify_mechanics(&ctx, change.global_x, change.global_y, change.global_z);
            }
            broadcast_changes(&ctx, changes);
        }

        // --- the ice under the eaves ---
        //
        // Icicles grown where meltwater or spray freezes and melted by the
        // thaw; see `logic::icicles`. The snowfall's questions of the
        // world, asked the same way.
        if icicles.due(tick_duration.as_secs_f32()) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            let world = Arc::clone(&ctx.world);
            let sunny = !raining && !crate::logic::animals::is_night(ctx.clock.time_of_day());
            let changes = icicles.pass(
                &*ctx.world,
                &around,
                sunny,
                ctx.clock.world_days(),
                |x, y, z| world.climate_at(x, y, z).0,
                |z| world.latitude_degrees(z),
            );
            for change in &changes {
                notify_mechanics(&ctx, change.global_x, change.global_y, change.global_z);
            }
            broadcast_changes(&ctx, changes);
        }

        // --- the rain, onto the boards it falls on ---
        //
        // Boards with open sky over them grey and, over years, rot; see
        // `logic::weathering`. The sky is noted every tick, so the boards
        // start drying the moment it clears; the positions are only
        // collected on a pass. **Mechanics are told**, and that matters here
        // more than for the snow: a board gone rotten holds like earth
        // (`falling::material_looseness`), and the collapse has to look at
        // the roof it is in.
        if weathering.due(tick_duration.as_secs_f32(), raining) && !handles.is_empty() {
            let around: Vec<(i32, i32, i32)> = handles
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (
                        x.floor() as i32,
                        (y.floor() as i32).clamp(0, primitive_shared::types::CHUNK_SIZE_Y as i32 - 1),
                        z.floor() as i32,
                    )
                })
                .collect();
            let changes = weathering.pass(&*ctx.world, &around, ctx.clock.day_length_seconds);
            for change in &changes {
                notify_mechanics(&ctx, change.global_x, change.global_y, change.global_z);
            }
            broadcast_changes(&ctx, changes);
        }

        split.mark(&ctx, crate::tick_split::TickPhase::Weather);
        // --- the ground, moving on its own ---
        //
        // Slopes that slide, roofs that sag, quakes -- and the warnings
        // before each; everything about it is in `logic::upheaval`. Here
        // because it needs where everybody is, the sky and the falling
        // blocks, and hands back what moved and what is to be told.
        let tick_seconds = tick_duration.as_secs_f32();
        let upheaval_due = ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner()).due(tick_seconds);
        if upheaval_due && !handles.is_empty() {
            step_upheaval(&ctx, &handles, 1.0);
        }

        // --- the dry summer, on the land ---
        //
        // Turf going yellow, earth cracking, shallow water going down, and
        // all of it back after the rain; see `logic::drought`. The notices
        // are said to each player as the stage under them changes.
        if drought_land.due(tick_seconds) && !handles.is_empty() {
            step_drought(&ctx, &handles, &mut drought_land, &mut drought_told);
        }

        // Forget the three per-player notes above about anyone who has
        // left. **A player id is never reused** -- `Registry::allocate_id`
        // is a counter -- so an entry for somebody who logged out can
        // never be read again, and nothing here ever removed one: the
        // maps grew by three entries per session for the life of the
        // process. Invisible on a server that is restarted daily and a
        // slow leak on one that is not.
        //
        // Guarded by the length rather than run every tick, so the
        // common case -- nobody left this tick -- is a comparison. The
        // sweep costs one pass over the maps, on the tick after a
        // departure and no other.
        if billed_position.len() > handles.len() {
            let online: std::collections::HashSet<PlayerId> =
                handles.iter().map(|handle| handle.id).collect();
            billed_position.retain(|id, _| online.contains(id));
            billed_grounded.retain(|id, _| online.contains(id));
            sent_entities.retain(|id, _| online.contains(id));
            was_submerged.retain(|id, _| online.contains(id));
        }

        split.mark(&ctx, crate::tick_split::TickPhase::Ground);
        // --- rafts, and whoever is standing on them ---
        //
        // Before the items and long before the snapshots: a rider's world
        // position is worked out here from their raft (see
        // `PlayerRuntime::aboard` and `rafts::tick`), so every snapshot sent
        // below has the rider and the raft at the same tick.
        let rafted = rafts::tick(&ctx, &handles, tick_duration.as_secs_f32());
        for (id, (dx, dy, dz)) in &rafted.carried {
            // **Riding is not walking.** The ground a rider covers on a
            // moving deck is the raft's, and billing it as a stride would
            // make a passenger at five blocks a second a sprinter, starving
            // for standing still. Moved by the carriage, the billed position
            // leaves only what they walked on the deck.
            if let Some(billed) = billed_position.get_mut(id) {
                billed.0 += dx;
                billed.1 += dy;
                billed.2 += dz;
            }
        }

        split.mark(&ctx, crate::tick_split::TickPhase::Rafts);
        // --- dropped items ---
        //
        // Stepped every tick, and that is all: nothing on the ground goes
        // into a pack unless a hand reaches for it (`pick_up`).
        // --- tumbleweeds ---
        //
        // Before the drops are stepped, because they are drops: a ball that
        // breaks loose here rolls on the same tick. The wind is handed to the
        // item store, which rolls every tumbleweed in it -- the ones the
        // country sends and the ones a player drops alike. See
        // `logic::tumbleweeds`.
        {
            let now = Instant::now();
            let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
            let wind = primitive_shared::raft::wind(ctx.clock.world_days(), weather).vector();
            let feet: Vec<(f64, f64, f64)> = handles
                .iter()
                .filter_map(|handle| {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    (!state.vitals.is_dead()).then_some(state.position)
                })
                .collect();
            let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            items.set_wind(wind);
            for at in feet {
                let near = items.tumbleweeds_near(at, logic::tumbleweeds::NEAR);
                let loose = logic::tumbleweeds::loose_ball(
                    at,
                    wind,
                    near,
                    tick_duration.as_secs_f32(),
                    &mut tumble_dice,
                    |x, z| logic::tumbleweeds_surface(&ctx.world, x, z, at.1),
                    |x, z| ctx.world.generator().biome_at(x, z),
                );
                if let Some(spot) = loose {
                    items.spawn(primitive_shared::types::BLOCK_TUMBLEWEED, 1, spot, (0.0, 0.0, 0.0), None, now);
                }
            }
        }

        {
            let now = Instant::now();
            ctx.items.lock().unwrap_or_else(|e| e.into_inner()).step(&ctx.world, tick_duration.as_secs_f32(), now);
        }

        // **Whatever a full queue refused, again** -- after the pick-ups,
        // which are the commonest change to a pack a tick makes. See
        // `resend_owed`.
        resend_owed(&ctx, &handles);

        // Where everybody is, sampled once and reused by the three
        // things that need it: the animals, which decide what to run
        // from; the growth sample, which walks out from players; and
        // nothing else, because everything else already has the
        // handles.
        // ...and who is carrying a lit torch, gathered under the same
        // lock: a wolf keeps off a flame in a hand as it keeps off a
        // hearth on the ground (`Animals::carrying_fire`), and the only
        // place the held item is known is the player's state.
        let mut fire_bearers: Vec<PlayerId> = Vec::new();
        // ...and what each of them is doing that an ear or an eye would
        // notice -- facing, working, jumping, sitting, bleeding -- for the
        // same reason and under the same lock: see `animals::PlayerSign`.
        let mut player_signs: Vec<logic::animals::PlayerSign> = Vec::new();
        // ...and who has a shield up and which way, for the wolves that go
        // round it (`animals::wounds::circles_the_guard`).
        let mut guards: Vec<(PlayerId, f32)> = Vec::new();
        // ...and the state each would cook in, for whatever comes off a
        // fire they are standing at (`smelting::cook_at`). Read here,
        // under the player's own lock, because the hearths are stepped
        // under the fires and the chests, and the player lock is never
        // taken inside those.
        let mut cooks: Vec<logic::smelting::Cook> = Vec::new();
        let where_everyone_is: Vec<(PlayerId, (f32, f32, f32))> = handles
            .iter()
            .map(|h| {
                let state = h.state.lock().unwrap_or_else(|e| e.into_inner());
                if state
                    .inventory
                    .block_in(state.selected_slot)
                    .is_some_and(primitive_shared::types::is_lit_torch)
                {
                    fire_bearers.push(h.id);
                }
                let now = std::time::Instant::now();
                let lately = |at: Option<std::time::Instant>| {
                    at.is_some_and(|at| now.duration_since(at) < std::time::Duration::from_secs(1))
                };
                player_signs.push(logic::animals::PlayerSign {
                    who: h.id,
                    facing: state.yaw,
                    working: state.digging_until.is_some_and(|until| until > now)
                        || lately(state.last_edit)
                        || lately(state.last_swing),
                    airborne: !state.on_ground && !state.flying,
                    // ...and crouched (`Posture::Crouching`), which is what
                    // the crouch key is for: a stalk.
                    low: state.sitting_on.is_some()
                        || state.sleeping_in.is_some()
                        || state.rowing.is_some()
                        || (state.crouching && !state.swimming && state.riding.is_none()),
                    wounded: state.vitals.health() < logic::survival::MAX_HEALTH * 0.5,
                    asleep: state.sleeping_in.is_some() && state.asleep_since.is_some(),
                    held: state.inventory.block_in(state.selected_slot),
                    reek: state.equipment.reek(),
                });
                if state.fight.is_guarding() {
                    guards.push((h.id, state.yaw));
                }
                // At the hearth, which is the station, with the hands a
                // cook uses: see `quality::Maker::craft` for why no tool
                // is `1.0` here.
                cooks.push(logic::smelting::Cook {
                    at: primitive_shared::geometry::narrow(state.position),
                    maker: maker_of(&state, true, 1.0, None),
                });
                (h.id, primitive_shared::geometry::narrow(state.position))
            })
            .collect();

        split.mark(&ctx, crate::tick_split::TickPhase::Items);
        // --- fires, and what grows ---
        //
        // Both hand back block changes, and both go out through the same
        // batching path the falling sand uses -- one message per chunk
        // per tick, however many cells changed.
        {
            let dt = tick_duration.as_secs_f32();
            // **Kept apart until they have been announced.** Both end up
            // in the same batch on the wire -- one message per chunk,
            // however many cells changed -- but a fire going out and a
            // bush filling again are two different events, and merging
            // the lists first would leave nothing to tell them apart by.
            // Every change `Fires::step` returns is a fire that has just
            // burnt through, and every change `Growth::step` returns is
            // something that grew; see both.
            let fire_changes = {
                let mut fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                fires.step(&*ctx.world, dt, simulation::DEFAULT_TICK_BUDGET)
            };
            // **The night passes when everybody is in bed, and only
            // then.** One sleeper on a server of five does not decide
            // what time it is for the other four -- that is the rule
            // every game of this shape settles on, and it settles on it
            // because the alternative is a player being marched into
            // morning by somebody they have never met.
            //
            // Singleplayer is the same code with one player in it,
            // which is the whole reason it is written this way: the
            // common case is not a special case.
            //
            // The hours skipped are *charged for*, not skipped over --
            // see `sleep_through_to_dawn` -- and they are skipped behind
            // every sleeper's closed eyes, never in front of them: see
            // `night_may_pass`.
            if night_may_pass(&handles) {
                pass_the_night(&ctx, &handles);
            }

            // A crop's air is the climate's, and the climate reads the fire
            // map (a fire beside a field warms it) -- so this step holds
            // two locks. The weather is read first and let go at once; the
            // fire map is taken *before* the growth queue, which is the
            // order the `/stats` line takes them in as well. A second order
            // anywhere is a deadlock waiting for a busy tick.
            let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
            let growth_changes = {
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut growth = ctx.growth.lock().unwrap_or_else(|e| e.into_inner());
                growth.watch(where_everyone_is.iter().map(|&(_, at)| at).collect());
                let soil = WorldSoil {
                    world: &ctx.world,
                    fires: &fires,
                    world_days: ctx.clock.world_days(),
                    weather,
                };
                growth.step(&*ctx.world, &soil, dt, simulation::DEFAULT_TICK_BUDGET)
            };
            // The carcasses, on the same budget: this only reconciles
            // the queue of changed cells -- a kill joining the list and
            // a butchered one leaving it. The *ageing* is on the rot
            // clock, four times a day, in `rot::Rot::pass`.
            {
                let mut carrion = ctx.carrion.lock().unwrap_or_else(|e| e.into_inner());
                carrion.reconcile(simulation::DEFAULT_TICK_BUDGET, |at| {
                    ctx.world.cached_block(at.0, at.1, at.2)
                });
            }
            // ...and the traps, on the same budget and the same terms: a
            // trap set joins the list here, and the filling is on the rot
            // clock (`rot::Rot::pass`).
            ctx.fishing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .reconcile(simulation::DEFAULT_TICK_BUDGET, |at| ctx.world.cached_block(at.0, at.1, at.2));
            for change in &fire_changes {
                fire_died(
                    &ctx,
                    (change.global_x, change.global_y, change.global_z),
                );
            }
            for change in &growth_changes {
                growth_step(
                    &ctx,
                    (change.global_x, change.global_y, change.global_z),
                    change.block_id,
                );
            }
            let mut changes = fire_changes;
            changes.extend(growth_changes);
            broadcast_changes(&ctx, changes);

            // ...and the fires in the ground, on their own hour. See
            // `step_pits`.
            step_pits(&ctx, f64::from(dt));

            // ...and the lines in the water. See `step_fishing`.
            step_fishing(&ctx, dt);
            // ...and the fish seen from the bank. See `step_rises`.
            step_rises(&ctx, dt);

            // ...and what the hearths set alight, the smoke they fill a
            // room with and the soot they lay on its ceiling. See
            // `step_wildfire`.
            step_wildfire(&ctx, &where_everyone_is, dt);

            // ...and, in a storm, the bolt that starts one. After the
            // wildfire rather than before it, so a tree lit this tick is
            // adopted by a clock that has already run: the fire starts
            // burning next tick rather than being stepped a tick before
            // it existed. See `step_lightning`.
            step_lightning(&ctx, &where_everyone_is, dt);

            // ...and the spits over the fires: the side down takes the heat
            // (`step_spits`). After the fires, so a fire that went out this
            // tick roasts nothing on it.
            step_spits(&ctx, dt);

            // ...and what the lit ones are cooking. After the fires
            // rather than with them: a hearth that has just gone out
            // this tick should not also finish a batch on it.
            //
            // The two locks are taken here and only here, in this
            // order, which is what keeps the lock order in this file a
            // fact rather than a hope.
            let cooked = {
                let mut fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                let mut smelting = ctx.smelting.lock().unwrap_or_else(|e| e.into_inner());
                let world = Arc::clone(&ctx.world);
                smelting.step(
                    &mut fires,
                    &mut chests,
                    move |at| world.cached_block(at.0, at.1, at.2),
                    &cooks,
                    dt,
                )
            };
            // Three lists rather than one: a hearth that drew a log is
            // sent to its watchers but is not a finished smelt, and a
            // hearth whose fire merely got hotter is sent so its gauge
            // moves -- see `smelting::Stepped`.
            for at in cooked.changed.iter().chain(&cooked.warming) {
                broadcast_chest_state(&ctx, *at);
            }
            for at in cooked.finished {
                smelting_finished(&ctx, at);
            }

            // ...and the hides on the racks, on the same tick and out of
            // the same two locks. Stepped on its own coarse interval
            // inside `Drying::step` rather than here, because twelve
            // minutes of curing does not need a twentieth-of-a-second
            // clock -- see `logic::drying`.
            //
            // The weather and the hour are read once and handed in, so
            // the racks and the players are looking at the same sky.
            let stepped = {
                let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                let mut racks = ctx.drying.lock().unwrap_or_else(|e| e.into_inner());
                // **The smoke of the room a rack hangs in** (`smoking`): the
                // wildfire's, taken last -- after the fire map, as
                // `burning::step_wildfire` orders the two -- and only when a
                // rack asks, so a step with no rack in a smoky room costs
                // nothing.
                let room_smoke = |at: crate::drying::RackPos| {
                    ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).smoke_at(at)
                };
                racks.step(
                    &ctx.world,
                    &fires,
                    &mut chests,
                    weather,
                    ctx.clock.world_days(),
                    dt,
                    &room_smoke,
                )
            };
            // **The bar has to move on its own.** A rack's contents do
            // not change for twelve minutes, so a screen told only about
            // changes to them would show one photograph for the whole of
            // the wait -- and the thing a player opened it to find out is
            // exactly what is happening in between. Once every step (two
            // seconds), and only to whoever has that rack open: see the
            // guard at the top of `broadcast_chest_state`.
            for at in stepped.advanced {
                broadcast_chest_state(&ctx, at);
                // The frame empties itself when the last skin is banked,
                // and the block has to stop showing one.
                refresh_rack_block(&ctx, at);
            }
            // ...and the peat set down on the ground, in the same sky. A sod
            // that turned -- half dried, back to wet in the rain, into a
            // brick -- is a different thing lying there, and everybody near
            // is told what (`tell_set_down`); the bar between moves nothing.
            let turned = {
                let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut chests = ctx.chests.lock().unwrap_or_else(|e| e.into_inner());
                let mut sods = ctx.peat.lock().unwrap_or_else(|e| e.into_inner());
                sods.step(&ctx.world, &fires, &mut chests, weather, ctx.clock.world_days(), dt)
            };
            for at in turned {
                tell_set_down(&ctx, at);
            }
            // ...and the walls drying in it, which change what the cell *is*:
            // a lift dry enough for the next, or daub washed off its rods.
            // Written as any edit is, so a washed lift that leaves air lets
            // the sand over it come down.
            let walls_changed = {
                let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                let mut wet = ctx.walls.lock().unwrap_or_else(|e| e.into_inner());
                // First whatever wet cells the chunks that came in since hold
                // and the list does not: what a crash between the edits' save
                // and `walls.bin`'s left wet for ever (`Walls::adopt`).
                for pos in ctx.world.take_arrivals() {
                    wet.adopt(ctx.world.edits_in(pos));
                }
                wet.step(&ctx.world, &fires, weather, ctx.clock.world_days(), dt)
            };
            for (at, now) in walls_changed {
                if ctx.world.set_block(at.0, at.1, at.2, now) {
                    broadcast_block(&ctx, at, now);
                    ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
                    notify_mechanics(&ctx, at.0, at.1, at.2);
                }
            }
            for at in stepped.finished {
                fire_plugin_hook(
                    &ctx,
                    "on_hide_cured",
                    vec![
                        plugins::Value::Int(at.0 as i64),
                        plugins::Value::Int(at.1 as i64),
                        plugins::Value::Int(at.2 as i64),
                    ],
                    None,
                );
            }
        }

        split.mark(&ctx, crate::tick_split::TickPhase::Fires);
        // --- the food, going off ---
        //
        // Four times a game day, every pack, chest and drop. The packs
        // are sent from inside; a chest that aged has to reach whoever
        // is standing at it. See `logic::rot`.
        for at in rot.pass(&ctx, tick_duration.as_secs_f32()) {
            broadcast_chest_state(&ctx, at);
        }

        // --- the caches in the ground ---
        //
        // What the ground let go of some other way than a spade, and what
        // the boars' noses found (`logic::caches`). Nothing to do, and
        // nothing locked past the first look, on a server with no caches.
        logic::caches::tick(&ctx, tick_duration.as_secs_f32(), &mut cache_noses);

        // --- the vermin ---
        //
        // After the food's own clock and before the animals move, so a rat
        // that raided a chest this tick is standing where it was standing
        // when it did. Three clocks, all slow (`logic::vermin`): the map of
        // where people live is warmed every tick and aged every ten
        // seconds, somewhere to put a rat is looked for every thirty, and
        // the containers near one are gone through every twenty.
        let raided = {
            let mut vermin = ctx.vermin.lock().unwrap_or_else(|e| e.into_inner());
            step_vermin(&ctx, &mut vermin, &where_everyone_is, tick_duration.as_secs_f32())
        };
        for at in raided {
            broadcast_chest_state(&ctx, at);
        }

        split.mark(&ctx, crate::tick_split::TickPhase::Food);
        // --- animals ---
        //
        // Stepped after the sky and the fires and before the snapshots,
        // so what is replicated this tick is where they actually are
        // rather than where they were. The blows come back as data for
        // the same reason a mechanic's changes do: what a hit *does* to
        // a player -- the death screen, the body left behind, the plugin
        // hook -- is the tick loop's business and not the boar's.
        {
            // The rafts' wind (`raft::wind`), read with the sky's lock let go
            // before the animals' is taken: a hunter who has watched the smoke
            // lean knows which side to come at a deer from.
            let (wind, raining) = {
                let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                (
                    primitive_shared::raft::wind(ctx.clock.world_days(), weather).vector(),
                    weather != primitive_shared::weather::Weather::Clear,
                )
            };
            // **Meat left lying, for the foxes**: where it is and nothing else,
            // read with the items' lock let go before the animals' is taken.
            // See `Animals::meat_lying`.
            let meat: Vec<(f32, f32, f32)> = ctx
                .items
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .filter(|item| is_meat(item.block))
                .map(|item| primitive_shared::geometry::narrow(item.position))
                .collect();
            let (blows, births, deaths, fallen, staked, dung, heavy, thefts) = {
                let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
                animals.meat_lying(meat);
                animals.carrying_fire(std::mem::take(&mut fire_bearers));
                animals.player_signs(std::mem::take(&mut player_signs));
                animals.guards(std::mem::take(&mut guards));
                animals.feel_wind(wind);
                animals.rain(raining);
                // The calendar the young grow by and the spring they are
                // born in. See `Animals::calendar`.
                animals.calendar(ctx.clock.world_days());
                let blows = animals.step(
                    &*ctx.world,
                    &where_everyone_is,
                    tick_duration.as_secs_f32(),
                    ctx.clock.time_of_day(),
                );
                // Drained with the same lock that produced them and
                // announced without it -- see `Animals::take_births`.
                (
                    blows,
                    animals.take_births(),
                    animals.take_deaths(),
                    animals.take_fallen(),
                    animals.take_staked(),
                    animals.take_dung(),
                    animals.heavy_feet(),
                    animals.take_thefts(),
                )
            };
            // **A pit's cover gives way under a deer, and under a person**
            // (`pitfall`): every heavy animal and every player, where they
            // stand after the step. Written with the animals' lock let go,
            // for the carcasses' reason.
            collapse_pit_covers(&ctx, heavy.iter().chain(where_everyone_is.iter().map(|(_, at)| at)).copied());
            for at in staked {
                broadcast_staked(&ctx, at);
            }
            // What the kept animals left, written after the lock is gone for
            // the carcasses' reason: `set_block` and the broadcast.
            for at in dung {
                lay_animal_dung(&ctx, at);
            }
            // ...and the bites they took out of the haystacks, on the same
            // terms. Its own drain rather than a ninth member of the tuple
            // above: a lock taken twice a tick is nothing, and the tuple is
            // everybody's.
            let hay_eaten = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).take_hay_eaten();
            for at in hay_eaten {
                bite_the_haystack(&ctx, at);
            }
            // ...and who the pythons have hold of, kept where they are held.
            let holds = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).take_holds();
            hold_the_held(&ctx, holds, tick_duration.as_secs_f32());
            // ...and what the woods' animals did to the world -- a stick of a
            // beaver's dam, a bear's mouthful of a berry bush or a hive, a
            // fox's of a carcass -- and the meat the foxes took off the ground,
            // on the same terms (`animals::woods`).
            let (edits, taken) = {
                let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
                (animals.take_edits(), animals.take_meat_taken())
            };
            for edit in edits {
                apply_animal_edit(&ctx, edit);
            }
            for (fox, at) in taken {
                let cell = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
                let mut took = None;
                ctx.items.lock().unwrap_or_else(|e| e.into_inner()).take_lying_in(
                    cell,
                    |block| {
                        let wanted = took.is_none() && is_meat(block);
                        if wanted {
                            took = Some(block);
                        }
                        wanted
                    },
                    1,
                );
                ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).fox_took(fox, took);
            }
            // ...and what the monkeys took, for the same reason: an
            // inventory is the tick loop's, not the animals'.
            for (who, thief) in thefts {
                rob_the_hand(&ctx, who, thief);
            }
            for (entity, at) in births {
                entity_appeared(&ctx, entity, at, true);
            }
            for entity in deaths {
                entity_appeared(&ctx, entity, (0.0, 0.0, 0.0), false);
            }
            // What the world killed rather than anybody's blow -- a fall, a
            // fire, held breath, the last of a spear's poison -- leaves a
            // body the way a spear's kill does. After the lock is gone:
            // `lay_carcass` takes the items and broadcasts.
            //
            // **Every** death comes this way now, a spear's included: the body
            // falls for `animals::FALL_SECONDS` first and the carcass goes
            // where it came to rest. See `Animals::fell`.
            for death in fallen {
                lay_carcass(&ctx, death);
            }
            for blow in blows {
                let Some(victim) = ctx.registry.get(blow.victim) else {
                    continue;
                };
                // What the animal does, rather than one verb for
                // everything alive: a boar gores and a wolf does not
                // have the tusks to.
                //
                // **Every species by name, and no `_` arm.** The catch-all
                // said "gored by a boar" and was wrong from the day the bear
                // arrived: a new hostile animal is exactly when nobody
                // remembers this line, so a new species is a compile error
                // here instead.
                use primitive_shared::animals::Species;
                // The words are the species' own (`Species::death_cause`),
                // because the client reads them back to say them again in
                // the player's language.
                let how = blow.species.death_cause();
                // ...and what the blow leaves on a body, on the same rule:
                // every species by name, so a new hunter is a compile error
                // here rather than an animal whose bite never bleeds. A
                // wolf's teeth cut and never break; a boar's tusk comes in
                // low and bruises what it cuts; a bear or a lion rears and
                // comes down with weight, which is what breaks an arm. See
                // `injury::Blow`.
                use primitive_shared::injury::Blow;
                let wound = match blow.species {
                    Species::Wolf => Blow::Bite,
                    Species::Boar => Blow::Tusk,
                    Species::Bear | Species::Lion => Blow::Claw,
                    Species::Hare
                    | Species::Deer
                    | Species::Sheep
                    | Species::Fowl
                    | Species::Zebra
                    | Species::Antelope
                    | Species::Fish
                    | Species::Cod
                    | Species::Trout
                    | Species::Pike
                    | Species::Herring
                    | Species::Gull
                    | Species::Rat
                    | Species::Monkey
                    | Species::Horse => Blow::Blunt,
                    // **A claw, and it is the only claw in the game that
                    // does not come with weight behind it.** A pinch cuts
                    // where a bear's swipe breaks, and half a point of it
                    // cannot break anything anyway (`Species::Crab`); what
                    // it gets right is the *kind* of hurt, so a hand that
                    // has been nipped bleeds a little rather than aching.
                    Species::Crab => Blow::Claw,
                    // **A forehoof coming down, with the biggest animal alive
                    // behind it**: no edge, all weight, and heavy enough to
                    // break -- which is `Crush`, the falling tree's blow. The
                    // elk is the only one of the five that lands one at all
                    // (`Species::damage`); the other four are named for the
                    // compile error above.
                    Species::Elk => Blow::Crush,
                    Species::Fox | Species::Beaver | Species::Duck | Species::Frog => Blow::Blunt,
                    // **Fangs are teeth**: a snake's bite cuts, a little, and
                    // what it does after is the venom's (`snake_bite`), not the
                    // wound's. The rat snake's is the deep one.
                    Species::Adder | Species::SandViper | Species::Cobra | Species::RatSnake => Blow::Bite,
                    // **Coils are weight with no edge**, the falling tree's blow
                    // spread round a body: what breaks under a python is ribs.
                    Species::Python => Blow::Crush,
                    // **An ostrich's kick ends in a claw** the length of a
                    // finger, with the fastest leg in the world behind it: the
                    // bear's swipe from below, which cuts and breaks.
                    Species::Ostrich => Blow::Claw,
                    // Named for the compile error; none of them lands a blow.
                    Species::Squirrel | Species::Turtle | Species::GrassSnake => Blow::Blunt,
                };
                // **From where the animal stood**, so a raised shield can be
                // asked about it; and a boar's charge, taken on a shield,
                // throws its holder back (`fight::BOAR_SHOVE`). The part is
                // still the teeth's roll.
                let aimed = logic::fight::Aimed {
                    shoves: blow.species == Species::Boar,
                    ..logic::fight::Aimed::from(primitive_shared::geometry::wide(blow.from))
                };
                let outcome = strike_player_aimed(&ctx, &victim, blow.damage, how, wound, aimed).outcome;
                let landed = !matches!(outcome, survival::Outcome::Unchanged);
                if landed {
                    report_vitals(&ctx, &victim, outcome);
                }
                // **What a snake's bite leaves in the blood**, and **what an
                // ostrich's kick does to where you are standing**: both the
                // victim's alone, whoever else is about.
                if landed {
                    snake_bite(&victim, blow.species);
                    if blow.species == Species::Ostrich {
                        kicked(&ctx, &victim, blow.from);
                    }
                }
            }
        }

        split.mark(&ctx, crate::tick_split::TickPhase::Animals);
        // --- riders, on the horses that have just moved ---
        //
        // After the animals and before the snapshots, for the reason the
        // rafts go first (`horses::tick`): the rider and the horse in one
        // snapshot are one instant. What a dead horse carried goes on the
        // ground here too.
        horses::spill(&ctx);
        for (id, (dx, dy, dz)) in horses::tick(&ctx, &handles) {
            // **Riding is not walking**, the raft's rule again: the ground a
            // horse covers is not a stride the rider is billed hunger for.
            if let Some(billed) = billed_position.get_mut(&id) {
                billed.0 += dx;
                billed.1 += dy;
                billed.2 += dz;
            }
        }

        // --- arrows ---
        //
        // After the animals, so an arrow meets a deer where it now is, and
        // before the snapshots, so what is sent is where the arrows are.
        // See `logic::fight::tick_arrows`.
        logic::fight::tick_arrows(&ctx, &handles, tick_duration.as_secs_f32());

        // --- prints in the ground ---
        //
        // After every body has moved this tick -- the players, the animals,
        // the horses under their riders -- so a footfall goes where the foot
        // now is, and before the snapshots for no reason but tidiness: the
        // prints go out on their own clock (`tracks::FLUSH_SECONDS`).
        step_tracks(&ctx, &handles, tick_duration.as_secs_f32());

        split.mark(&ctx, crate::tick_split::TickPhase::Arrows);
        // Falling blocks, dropped items and animals, bucketed the same
        // way the players are: built once per tick, queried once per
        // player, so the cost is what is actually near people rather
        // than players x entities. See `EntityGrid`.
        let entity_grid = {
            let sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            let items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
            let rafts = ctx.rafts.lock().unwrap_or_else(|e| e.into_inner());
            let arrows = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner());
            let states: Vec<primitive_shared::protocol::EntityState> = sim
                .entities()
                .iter()
                .map(|e| e.state())
                .chain(items.states())
                .chain(animals.states())
                .chain(rafts.states())
                .chain(arrows.states())
                .collect();
            players::EntityGrid::build(states, radius).with_wrap(ctx.world.wrap())
        };

        split.mark(&ctx, crate::tick_split::TickPhase::EntityGrid);
        if !handles.is_empty() {
            // Sample every player once, then reuse that sample for all
            // recipients. Sampling per recipient would be O(n²) lock
            // acquisitions instead of O(n).
            let states: Vec<(PlayerId, PlayerState)> = handles
                .iter()
                .map(|h| (h.id, h.player_state()))
                .collect();
            // Each player's own line, kept for them before the grid takes
            // the list: see `ServerMessage::YourFigure`.
            let own: Vec<PlayerState> = states.iter().map(|&(_, state)| state).collect();
            // Built once per tick and queried once per player, instead
            // of every player being compared against every other. See
            // `InterestGrid` for the arithmetic that made this worth
            // doing.
            let grid = players::InterestGrid::build(states, radius).with_wrap(ctx.world.wrap());

            // Rebuilt each tick, so a player who has gone is forgotten and
            // one who comes back is sent their figure afresh.
            let mut figures_now = std::collections::HashMap::with_capacity(handles.len());
            for (handle, own) in handles.iter().zip(own) {
                // **Measured against the line last sent, not last tick's.**
                // It was kept every tick whether it went or not, so a change
                // smaller than `same_figure` lets pass *a tick* was never
                // sent however far it added up: a rower's seat turns with
                // the raft by a fortieth of a radian a tick, and their own
                // line kept the heading they took the oars at for the whole
                // of a turn right round.
                let sent = match figures_sent.get(&handle.id) {
                    Some(sent) if sent.same_figure(&own) => *sent,
                    _ => {
                        handle.send(ServerMessage::YourFigure(own));
                        own
                    }
                };
                figures_now.insert(handle.id, sent);
                let origin = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.position
                };
                grid.nearby(origin, radius, handle.id, &mut visible);
                if !visible.is_empty() {
                    handle.send(ServerMessage::Snapshot {
                        tick,
                        states: visible.clone(),
                    });
                    ctx.metrics.snapshots_sent.fetch_add(1, Ordering::Relaxed);
                }

                // Entities get the same interest filtering as players.
                //
                // **And an explicit empty set when the last one leaves**,
                // which the players' snapshots do not need and this does.
                // The old contract was "a client drops whatever it stops
                // hearing about", with a 150 ms timeout on the client
                // doing the dropping -- so removal and *silence* were the
                // same signal, and the timeout had to be short enough to
                // make a picked-up item vanish promptly. Three dropped
                // messages in a row then blinked a dropped block out of
                // existence, and chunk data shares this queue, so a
                // player streaming terrain saw exactly that.
                //
                // One empty message when the set empties separates the
                // two: removal is a snapshot that omits the thing, and
                // the client's timeout goes back to being a backstop for
                // a dead connection. It costs one message per player per
                // time the last nearby entity leaves, which is nothing.
                entity_grid.nearby(origin, radius, &mut visible_entities);
                let had_entities = sent_entities.insert(handle.id, !visible_entities.is_empty());
                if !visible_entities.is_empty() || had_entities == Some(true) {
                    handle.send(ServerMessage::Entities {
                        tick,
                        states: visible_entities.clone(),
                    });
                }
            }
            figures_sent = figures_now;
            split.mark(&ctx, crate::tick_split::TickPhase::Snapshots);

            // Breathing, then regeneration. Both every tick, because
            // both are continuous -- but `Vitals` only reports a change
            // once it adds up to something worth a packet, so this is
            // almost always free.
            //
            // Drowning is judged against the *server's* world at the
            // server's copy of the player's position, for the same
            // reason the swim check in the anti-cheat is: a client that
            // decided for itself whether its own head was under water
            // would be a client that never drowns.
            for handle in &handles {
                let (position, dead, downed, lying) = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    (
                        state.position,
                        state.vitals.is_dead(),
                        state.vitals.is_downed(),
                        // The yaw the sleeper was laid at, which is the way
                        // their head points: see `lying_place`.
                        state.sleeping_in.map(|_| state.yaw),
                    )
                };
                if !dead {
                    // **A body on the ground breathes at the ground.** The
                    // standing eye height here let a downed player lie in
                    // knee-deep water with the underwater view on their
                    // screen and never lose a breath, because the server
                    // was asking about a head a block above the one the
                    // client was drawing from. See `downed::CRAWL_EYE`.
                    let eye_height = if downed {
                        primitive_shared::downed::CRAWL_EYE
                    } else {
                        primitive_shared::geometry::EYE_HEIGHT
                    };
                    let eye = (
                        position.0,
                        position.1 + f64::from(eye_height),
                        position.2,
                    );
                    // How deep the cell at eye level actually is, not
                    // merely whether it holds water: a cell can hold an
                    // eighth of a puddle now that water flows, and the
                    // client draws -- and the collider reads -- exactly
                    // this line. See `fluid::covers_with_above`.
                    //
                    // **And the cell over it**, which is what makes the
                    // difference at depth. A full cell of water stops
                    // `SURFACE_DROP` short of its ceiling, so without
                    // the block above in hand the top twelve per cent of
                    // every submerged cell read as air: a player on the
                    // sea floor whose eyes landed in that band had their
                    // breath handed back every tick, and drowning deep
                    // under water was a matter of where you happened to
                    // be standing.
                    //
                    // **A sleeper's is the pillow's cell**, so the "went
                    // under" a mod is handed names the cell the breath was
                    // actually billed from (`geometry::lying_eye`) rather
                    // than a cell a block over the sleeper's face.
                    let head = match lying {
                        Some(yaw) => primitive_shared::geometry::lying_eye(
                            primitive_shared::geometry::narrow(position),
                            yaw,
                        ),
                        None => (eye.0 as f32, eye.1 as f32, eye.2 as f32),
                    };
                    let eye_cell = (
                        head.0.floor() as i32,
                        head.1.floor() as i32,
                        head.2.floor() as i32,
                    );
                    // The rule itself lives in `head_under_water` now,
                    // because `PlayersApi::is_submerged` asks the same
                    // question and two copies of the twelve per cent at
                    // the top of a full cell is exactly the sort of
                    // duplicate that took a player drowning on the sea
                    // floor to find the first time.
                    // **A sleeper breathes at the pillow**, which is not
                    // over their feet and not at a standing height: see
                    // `body::sleeper_head_under_water`. Asked at
                    // `EYE_HEIGHT`, a bedroom the river had got into took no
                    // breath at all -- the same bug the downed body had, one
                    // posture along.
                    let head_under = match lying {
                        Some(yaw) => primitive_shared::body::sleeper_head_under_water(
                            primitive_shared::geometry::narrow(position),
                            yaw,
                            |x, y, z| ctx.world.wet_block(x, y, z),
                        ),
                        None => head_under_water_at(&ctx, position, eye_height),
                    };
                    // ...and whether the water is past the waist, which is
                    // what everybody else draws them by. See
                    // `Posture::Swimming`.
                    //
                    // **...or the head is under it, for a body lying along
                    // the water whose waist is in the rock.** A swimmer lies
                    // down into the top of their own body (`physics::
                    // LYING_ALONG`), and through a flooded tunnel a block high
                    // their feet -- and the waist a standing body's middle is
                    // asked at -- are in the floor under it. Asked of the
                    // waist alone, a swimmer going through one was drawn to
                    // everybody else standing in the rock with their head in
                    // the water. Not for a sleeper, whose head is the pillow's.
                    let swimming = waist_in_water(&ctx, position) || (lying.is_none() && head_under);
                    handle.state.lock().unwrap_or_else(|e| e.into_inner()).swimming = swimming;
                    // The crossing, either way, for the mods. Recorded
                    // before anything else happens with it so that a
                    // player who drowns this tick still gets the
                    // "went under" they earned.
                    let before = was_submerged.insert(handle.id, head_under);
                    // A player nobody has looked at yet crossed nothing.
                    // Their first reading is where they are standing,
                    // not a change -- and somebody who joins already in
                    // a lake did not *enter* it. A mod that cares asks
                    // `PlayersApi::is_submerged` on `PlayerJoined`.
                    if before.is_some_and(|was| was != head_under) {
                        player_water_line(&ctx, handle.id, eye_cell, head_under);
                    }
                    // **Standing in a fire burns, and so does standing on
                    // one.** The feet's cell and the eye's, because a
                    // campfire is a quarter of a cell tall; and the cell
                    // under the feet, because a burning pit fills its
                    // cell and a player on it is in the air above the
                    // fire. See `survival::touches_fire`.
                    let in_fire = survival::touches_fire(primitive_shared::geometry::narrow(position), &[(eye.1 - position.1) as f32], |x, y, z| {
                        ctx.world.cached_block(x, y, z)
                    });
                    // **The torch burns down**, and it burns in seconds
                    // rather than in ticks: the counter is hundredths of
                    // a second (see `types::TORCH_LIFE`), so the same wad
                    // lasts the same forty-five seconds on a server
                    // ticking at twenty hertz and on one ticking at
                    // five. A torch measured in ticks would be a
                    // different item on every host.
                    //
                    // Only the torch actually in the hand. One in the
                    // pack is a torch nobody is holding to the dark, and
                    // burning it there would mean a player's spare
                    // torches went out while they walked.
                    {
                        let (slot, went_out) = {
                            let mut state =
                                handle.state.lock().unwrap_or_else(|e| e.into_inner());
                            let slot = state.selected_slot;
                            // Hundredths, so a twenty-hertz tick is
                            // exactly five of them and nothing has to be
                            // carried over -- see `types::TORCH_LIFE`.
                            let steps = (tick_duration.as_secs_f32() * 100.0) as u32;
                            let burn = state.inventory.burn_torch(slot, steps);
                            // **Under water a torch goes out at once**
                            // (`types::doused_torch`): a fibre wad drowned to
                            // the stick, a tarred one put out whole and
                            // relightable. "а что с факелами под водой?" --
                            // a torch carried along the bed of a lake burnt
                            // there as in the air.
                            //
                            // **By the head, not the waist** (`head_under`,
                            // the breath's own question). A body wading or
                            // swimming at the surface holds a torch up out of
                            // the water, as anybody fording a river with one
                            // does; a body with its head under has its arms
                            // under with it. Rejected: the waist
                            // (`swimming`), which put a torch out in the hand
                            // of a player wading chest-deep with it held
                            // over their head -- the very crossing a torch
                            // is carried across a ford for.
                            let doused = if burn == primitive_shared::inventory::TorchBurn::Burning && head_under {
                                state.inventory.douse_torch(slot)
                            } else {
                                None
                            };
                            // **The rain puts a torch out**, under an open
                            // sky and never under a roof: `rained_on` is the
                            // rain reaching this player, not merely falling.
                            // A fibre wad drowns in a shower, a tarred one only
                            // now and then in a storm (`types::torch_rain_chance`).
                            // Rolled per tick on the clock and the player, so
                            // it is the same storm on any host.
                            let drowned = burn == primitive_shared::inventory::TorchBurn::Burning
                                && doused.is_none()
                                && state.ambient.rained_on
                                && state.inventory.block_in(slot).is_some_and(|held| {
                                    let storm = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather()
                                        == primitive_shared::weather::Weather::Storm;
                                    let chance = primitive_shared::types::torch_rain_chance(held, storm)
                                        * tick_duration.as_secs_f32();
                                    let seed = ctx.clock.tick() ^ handle.id.wrapping_mul(0x9E37_79B9_7F4A_7C15);
                                    primitive_shared::injury::roll(seed) < chance
                                })
                                && state.inventory.put_out_torch(slot);
                            let went_out = if burn == primitive_shared::inventory::TorchBurn::WentOut || drowned {
                                Some(primitive_shared::types::BLOCK_TORCH_SPENT)
                            } else {
                                doused
                            };
                            // **And the owner is told**, by the snapshot every
                            // other change to a pack goes out by. Nothing
                            // marked the pack changed when a torch went out
                            // here, so the hand went on drawing a flame the
                            // server had put out -- in the rain, at the end of
                            // the wad and under water alike -- until the pack
                            // happened to change for some other reason.
                            if went_out.is_some() {
                                state.inventory_dirty = true;
                            }
                            (slot, went_out)
                        };
                        if let Some(now) = went_out {
                            held_slot_changed(&ctx, handle.id, slot, Some(now));
                            send_inventory(handle);
                        }
                    }
                    // Read before the player's lock is taken: the wildfire's
                    // lock is never held under it.
                    let smoke = ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).smoke_at(eye_cell);
                    let drowning = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let burned = state.vitals.burn(in_fire, tick_duration.as_secs_f32());
                        if !matches!(burned, survival::Outcome::Unchanged) {
                            drop(state);
                            report_vitals(&ctx, handle, burned);
                            state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        }
                        // **The smoke of a fire in a closed room** is breathed
                        // where water is not. See `Vitals::breathe_smoke`.
                        if head_under {
                            state.vitals.breathe(true, tick_duration.as_secs_f32())
                        } else {
                            state.vitals.breathe_smoke(smoke, tick_duration.as_secs_f32())
                        }
                    };
                    // `report_vitals` already announces a death, closes
                    // the chest screen and fires the plugin hook.
                    if !matches!(drowning, survival::Outcome::Unchanged) {
                        report_vitals(&ctx, handle, drowning);
                    }
                    // The meter, when it has changed. A player who
                    // drowns with no warning on screen has been ambushed
                    // by a rule -- the fog says "under water", not "for
                    // how much longer".
                    //
                    // **On change, including the change back to full.**
                    // Sending only while the head was under meant the
                    // last thing a client ever heard was "nearly out of
                    // air", and it kept the bar on screen for the rest
                    // of the session -- through surfacing, through
                    // drowning, through respawning.
                    let breath = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let now = state.vitals.breath_fraction();
                        // A hundredth is under a pixel of the bar, and
                        // this runs twenty times a second per player.
                        if (now - state.breath_reported).abs() > 0.01 {
                            state.breath_reported = now;
                            Some(now)
                        } else {
                            None
                        }
                    };
                    if let Some(fraction) = breath {
                        handle.send(ServerMessage::Breath { fraction });
                    }
                    // ...and the smoke, on the same terms: a twentieth is
                    // under a shade of the fog, and the last reading is
                    // always nought once the room clears.
                    let smoke_news = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let moved = (smoke - state.smoke_reported).abs() > 0.05;
                        let cleared = smoke == 0.0 && state.smoke_reported != 0.0;
                        if moved || cleared {
                            state.smoke_reported = smoke;
                            Some(smoke)
                        } else {
                            None
                        }
                    };
                    if let Some(thickness) = smoke_news {
                        handle.send(ServerMessage::Smoke { thickness });
                    }
                    // The way back: a body emptied, broken or burnt comes
                    // off the map. See `forget_recovered_bags`.
                    forget_recovered_bags(&ctx, handle);
                    // ...and the way *there*: the circle round a player
                    // with a map on them fills in as they walk. See
                    // `walk_the_trail` for why it is asked every tick.
                    walk_the_trail(handle);
                }

                // --- warmth, and the water it costs ---
                //
                // Before hunger, because being cold is what makes a
                // player hungry (`body::shiver_hunger_multiplier`) and
                // being hot is what makes them thirsty
                // (`body::thirst_multiplier`) -- so the temperature has
                // to be this tick's before either bill is worked out.
                //
                // The *world* half of it is resampled on a slow interval
                // and held in between; the body keeps drifting toward
                // whatever the last sample said, every tick. See
                // `logic::climate` for why that is not a compromise.
                let (ambient, worn, wetness) = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.since_ambient += tick_duration.as_secs_f32();
                    let due = state.since_ambient >= climate::SAMPLE_INTERVAL_SECS;
                    let worn = state.equipment.worn();
                    if due {
                        let position = state.position;
                        // The lock on the player is dropped before the
                        // fire map is taken, and taken again after.
                        // Every other path in this file that touches
                        // both takes them in this order, and that is
                        // what keeps the lock order in this server a
                        // fact rather than a hope.
                        state.since_ambient = 0.0;
                        drop(state);
                        let weather =
                            ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
                        // **The room, with the shelters' lock let go before
                        // the fires' is taken** and taken again after: the
                        // lock order stays the fact the note above says it
                        // is. See `logic::shelters` for why the room is
                        // cached and the warmth is the room's.
                        let days = ctx.clock.world_days();
                        let wind = primitive_shared::raft::wind(days, weather);
                        let feet_cell = (
                            position.0.floor() as i32,
                            position.1.floor() as i32,
                            position.2.floor() as i32,
                        );
                        let (room, afterglow) = {
                            let mut shelters = ctx.shelters.lock().unwrap_or_else(|e| e.into_inner());
                            let room = shelters.room_at(&ctx.world, feet_cell);
                            let afterglow = room.as_deref().map_or(0.0, |r| shelters.warmth(r, f64::from(days)));
                            (room, afterglow)
                        };
                        let (sampled, reading, hearth) = {
                            let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                            climate::Ambient::of_player(
                                &ctx.world,
                                &fires,
                                primitive_shared::geometry::narrow(position),
                                days,
                                weather,
                                room.as_deref().map(|room| climate::Indoors { room, wind, afterglow }),
                            )
                        };
                        if let Some(room) = &room {
                            ctx.shelters
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .warmed(room, wind, hearth, f64::from(days));
                        }
                        let mut state =
                            handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        state.ambient = sampled;
                        if state.shelter_reported.is_none_or(|told| told.differs(&reading)) {
                            state.shelter_reported = Some(reading);
                            handle.send(ServerMessage::Shelter { reading });
                        }
                        let wetness = sampled.step_wetness_dressed(
                            state.vitals.wetness(),
                            climate::SAMPLE_INTERVAL_SECS,
                            worn.shed_rain,
                        );
                        // **The pack gets wet with the body** (`wet`): at
                        // once in a swim, once the coat is through in the
                        // rain, and dry again after a while by a fire or in
                        // the sun. Decided on the sample, where the rain and
                        // the water are already known, and sent only when a
                        // slot changed -- which is almost never.
                        let (weather, drying) = primitive_shared::wet::pack_weather(
                            sampled.swimming,
                            sampled.rained_on,
                            wetness,
                            sampled.near_fire,
                            sampled.sun_c > 0.0,
                            state.pack_drying,
                            climate::SAMPLE_INTERVAL_SECS,
                        );
                        state.pack_drying = drying;
                        // A clay seal in the pack is mud in the same soaking
                        // (`seal`), and the player is told: it is the one
                        // thing the river took that is not on the slot's face.
                        let clay_went = weather == primitive_shared::wet::PackWeather::Soak
                            && primitive_shared::seal::clay_sealed_in(&state.inventory);
                        if primitive_shared::wet::weather_inventory(&mut state.inventory, weather) {
                            if clay_went {
                                handle.send(ServerMessage::Notice {
                                    what: primitive_shared::notice::Notice::ClaySealSoftened,
                                });
                            }
                            state.inventory_dirty = true;
                            let slot = state.selected_slot;
                            let held = state.inventory.block_in(slot);
                            drop(state);
                            held_slot_changed(&ctx, handle.id, slot, held);
                            send_inventory(handle);
                            state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        }
                        (sampled, worn, wetness)
                    } else {
                        (state.ambient, worn, state.vitals.wetness())
                    }
                };
                let exposure = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.vitals.warm(
                        ambient.exposure(),
                        worn.insulation,
                        worn.shade,
                        wetness,
                        tick_duration.as_secs_f32(),
                    )
                };
                if !matches!(exposure, survival::Outcome::Unchanged) {
                    report_vitals(&ctx, handle, exposure);
                }

                // Hunger, before regeneration and not after: an empty
                // stomach is what *stops* a wound closing, and the two
                // running the other way round would heal a starving
                // player for one tick out of every one.
                //
                // What the player was doing is read off two things the
                // server already knows -- how far they moved since the
                // last tick, and whether they finished a block edit
                // recently. Neither is something a client asserts, which
                // is the whole point: a "I am not sprinting" flag is a
                // flag a cheat client never sets.
                let starving = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let moved = billed_position
                        .get(&handle.id)
                        .map(|&(x, _, z)| {
                            let (dx, dz) = (state.position.0 - f64::from(x), state.position.2 - f64::from(z));
                            (dx * dx + dz * dz).sqrt()
                        })
                        .unwrap_or(0.0);
                    let rose = billed_position
                        .get(&handle.id)
                        .is_some_and(|&(_, y, _)| state.position.1 > f64::from(y + 0.05));
                    let was_grounded = billed_grounded
                        .insert(handle.id, state.on_ground)
                        .unwrap_or(true);
                    if was_grounded && !state.on_ground && rose {
                        state.vitals.jumped();
                    }
                    billed_position.insert(handle.id, primitive_shared::geometry::narrow(state.position));
                    let effort = survival::Effort {
                        // Faster than a walk can only be a sprint. The
                        // threshold sits between the two rather than at
                        // the sprint speed itself, so a player shoved
                        // downhill by their own momentum is not billed
                        // for running.
                        sprinting: moved / f64::from(tick_duration.as_secs_f32()) > f64::from(SPRINT_THRESHOLD),
                        mining: state.last_edit.is_some_and(|at| {
                            at.elapsed() < std::time::Duration::from_secs(1)
                        })
                            // **Rowing is work**, billed as the work a pick
                            // is: the oars' pace costs food, and the sail's
                            // does not -- which is half of why a sail is
                            // worth four leathers. Read off the server's own
                            // oars, not anything the rower claims about them.
                            || rafted.pulling.contains(&handle.id),
                        // **Swimming is work, and the server decides
                        // whether it is happening.** Read off the
                        // server's own copy of the world at the
                        // server's own copy of the position -- the same
                        // question the breath clock asks a few lines
                        // down -- because a client that said "I am not
                        // swimming" would otherwise cross an ocean for
                        // nothing. See `survival::Effort::swimming`.
                        swimming: head_under_water(&ctx, state.position),
                    };
                    // The stages of an empty stomach and skin are counted
                    // in the world's days (`food::STARVATION_GRACE_DAYS`,
                    // `body::Thirst`), so the body is told how long one is.
                    state.vitals.set_day_length(ctx.clock.day_length_seconds());
                    state.vitals.digest(effort, tick_duration.as_secs_f32())
                };
                if !matches!(starving, survival::Outcome::Unchanged) {
                    report_vitals(&ctx, handle, starving);
                }
                let food_changed = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.vitals.needs_food_report()
                };
                if food_changed {
                    send_nourishment(handle);
                }

                // --- thirst ---
                //
                // The same `Effort` hunger was just billed against, in
                // the vocabulary `body` uses. Two names for one fact
                // rather than two measurements: the tick loop worked out
                // what this player was doing once, above, and neither
                // meter gets to disagree with the other about it.
                let parched = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let moved = billed_position
                        .get(&handle.id)
                        .map(|&(x, _, z)| {
                            let (dx, dz) = (state.position.0 - f64::from(x), state.position.2 - f64::from(z));
                            (dx * dx + dz * dz).sqrt()
                        })
                        .unwrap_or(0.0)
                        / f64::from(tick_duration.as_secs_f32());
                    let exertion = primitive_shared::body::Exertion {
                        moving: moved > 0.6,
                        sprinting: moved > f64::from(SPRINT_THRESHOLD),
                        working: state.last_edit.is_some_and(|at| {
                            at.elapsed() < std::time::Duration::from_secs(1)
                        }),
                    };
                    state
                        .vitals
                        .drink_down(exertion, tick_duration.as_secs_f32())
                };
                if !matches!(parched, survival::Outcome::Unchanged) {
                    report_vitals(&ctx, handle, parched);
                }

                // **Tiredness, and the three ways it moves.** Asleep
                // it drains fast and the player is pinned; sitting on
                // a stool it trickles off while they stay there; and
                // otherwise it fills, slowly, all day. One place, so
                // the three can never disagree about which is
                // happening. See `body::WAKING_SECONDS`.
                let (tired, get_up) = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let dt = tick_duration.as_secs_f32();
                    // A sleeper whose bed has gone -- broken, burnt,
                    // dug out from under them -- is a player lying in a
                    // hole. They wake, which is also what stops
                    // `sleeping_in` outliving the block it names.
                    let bed_gone = state.sleeping_in.is_some_and(|at| {
                        ctx.world
                            .cached_block(at.0, at.1, at.2)
                            .and_then(primitive_shared::body::Rest::of)
                            .is_none()
                    });
                    // ...and so does one that something is *hitting*
                    // (`survival::Harm::Blow`). Not one the cold or a bad
                    // swallow is working on: those used to wake a sleeper on
                    // every tick of themselves, so a player who got into bed
                    // the tick before the exposure clock next fired was
                    // thrown straight back out of it with no wolf in sight.
                    // The bed refuses a freezing body at the door instead
                    // (`lie_down`), which is a refusal a player can act on.
                    let hurt = state.vitals.last_blow_elapsed() < 1.0;
                    let woken = state.sleeping_in.is_some() && (bed_gone || hurt);
                    // A player who walked off their stool, or whose stool
                    // was broken under them, is not sitting on it any
                    // more. The distance is a stride's worth rather than
                    // the block and a quarter it used to be: the server
                    // puts a sitter exactly on the seat, so any real step
                    // is getting up, and the old allowance kept a player
                    // resting while they worked at the bench beside it.
                    // What is under them, read once: whether it is still a
                    // seat decides whether they are still sitting, and
                    // which seat decides how fast they rest.
                    let seat_block = state
                        .sitting_on
                        .and_then(|seat| ctx.world.cached_block(seat.0, seat.1, seat.2));
                    let risen = state.sitting_on.is_some_and(|seat| {
                        let (dx, dy, dz) = (
                            state.position.0 - f64::from(seat.0 as f32 + 0.5),
                            state.position.1 - f64::from(seat.1 as f32),
                            state.position.2 - f64::from(seat.2 as f32 + 0.5),
                        );
                        // Any seat, not the stool by name: a chair checked
                        // against `BLOCK_STOOL` here stood its sitter up on
                        // the first tick, as if it had been broken.
                        let gone = !seat_block.is_some_and(primitive_shared::types::is_seat);
                        gone || dx * dx + dz * dz > 0.6 * 0.6 || dy.abs() > 1.0
                    });
                    let sleeping = state.sleeping_in.filter(|_| !woken);
                    let sitting = state.sitting_on.is_some() && !risen;
                    // Both are stood up below, once the lock is let go:
                    // `stand_up` has to look at the world to find a place.
                    let get_up = woken || risen;
                    let outcome = if let Some(rest) = sleeping.and_then(|at| {
                        ctx.world
                            .cached_block(at.0, at.1, at.2)
                            .and_then(primitive_shared::body::Rest::of)
                    }) {
                        let floor = 1.0 - rest.recovery();
                        state.vitals.rest(
                            dt,
                            primitive_shared::body::SLEEP_RECOVERY_PER_SECOND,
                            floor,
                        )
                    } else if sitting {
                        // The seat decides the rate: a chair rests half
                        // again as fast as a stool (`body::sitting_recovery`).
                        state.vitals.rest(
                            dt,
                            primitive_shared::body::sitting_recovery(seat_block.unwrap_or(0)),
                            0.0,
                        )
                    } else {
                        state.vitals.tire(dt)
                    };
                    (outcome, get_up)
                };
                if get_up {
                    stand_up(&ctx, handle, None);
                }
                // **Not reported here.** Tiredness is a gauge, and it
                // rides with the other two on `send_body` below -- see
                // `Vitals::needs_body_report`, which explains what
                // sending it as a health event cost. What this arm is
                // for is the *deaths*: `rest` and `tire` cannot kill
                // anybody, so an outcome that is not `Unchanged` is
                // simply a number that moved.
                let _ = tired;

                // **Wounds bleed and mend here**, six times as fast in a
                // bed -- which is what makes sleep the second half of the
                // answer to a cut or a break. Beside the tiredness because
                // both ask the same question of the same tick: is this
                // player lying down?
                //
                // **The outcome goes to `report_vitals`.** Bleeding can
                // kill, and a `Died` dropped here is a player at zero
                // walking about -- the shape of the bug that once made a
                // starving sleeper immortal. A `Changed` is only worth a
                // packet when the bar has visibly moved, on the rule
                // `needs_report` keeps for everything else: a cut bleeds a
                // crumb every tick.
                //
                // It used to say "your leg has mended" in the chat. The
                // client says it now, in the player's language, off the
                // `Injuries` it is sent.
                {
                    let (outcome, bar_moved, drip) = {
                        let mut state =
                            handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let asleep = state.sleeping_in.is_some();
                        let outcome = state.vitals.mend(tick_duration.as_secs_f32(), asleep);
                        // ...and what an open cut sheds, a drop at a time,
                        // from the hip rather than the chest: a drip runs
                        // down before it falls. See `Vitals::drips`.
                        let drops = state.vitals.drips(tick_duration.as_secs_f32());
                        let (x, y, z) = state.position;
                        // ...from the hip of a body on its feet, and from the
                        // body itself when it is on the ground (`chest_of`).
                        let hip = if lying_down(&state) { f64::from(LYING_CHEST) } else { 0.9 };
                        let drip = (drops > 0).then_some(((x, y + hip, z), drops));
                        (outcome, state.vitals.needs_report(), drip)
                    };
                    if let Some((at, drops)) = drip {
                        broadcast_blood(&ctx, at, drops);
                    }
                    match outcome {
                        survival::Outcome::Died { .. } => report_vitals(&ctx, handle, outcome),
                        survival::Outcome::Changed if bar_moved => {
                            report_vitals(&ctx, handle, outcome)
                        }
                        _ => {}
                    }
                    send_injuries(handle);
                }

                // **A downed body's clock**, after everything this tick that
                // could have saved it -- the fire's warmth, the breath, the
                // bandage the connection task put on a moment ago -- and
                // before the next tick can take any more from it. Raised is
                // a `Changed` (the bar has three points on it again) and the
                // clock running out is a `Died`, down the one reporting path
                // every death takes. See `primitive_shared::downed`.
                step_downed_body(&ctx, handle, tick_duration.as_secs_f32());

                // Whatever the block above decided, the client is told
                // if it changed -- including the two involuntary
                // wakings, which are the cases where a silent server
                // would leave a player's controls dead.
                send_asleep(handle);

                // ...and what bad water is still taking. Beside the
                // thirst because it *is* the thirst's other half: what
                // a player drank decides both how full they are and
                // how ill. See `Vitals::sicken`.
                //
                // **Told when the bar has visibly moved**, on the rule the
                // bleeding above keeps. It was a `Health` message every tick
                // of an illness -- twenty a second for the three quarters of
                // a minute a raw fish lasts -- and the client drew each one
                // as a blow: a burst of blood at the chest, a kick of the
                // camera and the hurt sound. That was the fountain a player
                // saw after eating a fish. The blood belongs to blows and
                // cuts now (`ServerMessage::Blood`), and a crumb of health
                // nobody can see is not worth a packet until it is a
                // twentieth of a point.
                let (ill, bar_moved) = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let ill = state.vitals.sicken(tick_duration.as_secs_f32());
                    (ill, state.vitals.needs_report())
                };
                match ill {
                    survival::Outcome::Died { .. } => report_vitals(&ctx, handle, ill),
                    survival::Outcome::Changed if bar_moved => report_vitals(&ctx, handle, ill),
                    _ => {}
                }

                // --- comfort ---
                //
                // **After everything it reads and before the healing it
                // scales**: the temperature, the tiredness, the wetness and
                // the wounds are this tick's by here, and `regenerate` below
                // is the one place the value is spent on the server. See
                // `primitive_shared::comfort`.
                //
                // The place is looked at every `SURVEY_SECONDS`, off the
                // world with the player's lock let go (the flood fill reads
                // up to a few thousand cells); the body settles every tick.
                {
                    let dt = tick_duration.as_secs_f32();
                    let survey_at = {
                        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        state.since_survey += dt;
                        let due = state.since_survey >= primitive_shared::comfort::SURVEY_SECONDS
                            && !state.vitals.is_dead();
                        if due {
                            state.since_survey = 0.0;
                        }
                        due.then_some(state.position)
                    };
                    if let Some(position) = survey_at {
                        let feet = (
                            position.0.floor() as i32,
                            position.1.floor() as i32,
                            position.2.floor() as i32,
                        );
                        let place = primitive_shared::comfort::survey(
                            |x, y, z| ctx.world.cached_block(x, y, z),
                            feet,
                        );
                        let due = {
                            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                            state.surroundings = place;
                            // Not in a bed, on a seat or in the air: a body
                            // lying down or mid-jump waits until it is
                            // standing somewhere.
                            state.vitals.goes_now(place.enclosure)
                                && state.on_ground
                                && state.sleeping_in.is_none()
                                && state.sitting_on.is_none()
                        };
                        if due {
                            leave_dung(&ctx, handle, feet);
                        }
                    }
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let place = state.surroundings;
                    let asleep = state.sleeping_in.is_some();
                    // The smoke as last reported rather than read again: it
                    // is within a twentieth of the real thickness, and taking
                    // the wildfire's lock a second time a tick for a number
                    // that settles over twenty seconds buys nothing.
                    let smoke = state.smoke_reported;
                    let (in_water, rained_on) =
                        (state.ambient.in_water, state.ambient.getting_wet && !state.ambient.in_water);
                    state.vitals.settle_comfort(place, asleep, smoke, in_water, rained_on, dt);
                }

                // ...and the two gauges, when either has moved far
                // enough to be worth a packet. See
                // `Vitals::needs_body_report`.
                //
                // ...and the stamina multiplier comfort is worth, past a
                // twentieth: finer than that is a bar filling a hair faster,
                // which nobody sees.
                let body_changed = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.vitals.needs_body_report(state.body_reported)
                        || (state.vitals.recovery() - state.recovery_reported).abs() > 0.05
                };
                if body_changed {
                    send_body(handle);
                }

                // The worn set, if a blow or a save changed it since the
                // last tick. Almost always free: `send_equipment`
                // returns immediately unless the dirty flag is set.
                send_equipment(handle);

                let (outcome, regained) = {
                    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    let before = state.vitals.health();
                    let outcome = state.vitals.regenerate(tick_duration.as_secs_f32());
                    (outcome, state.vitals.health() - before)
                };
                // The mods hear about every heal, this one included --
                // see `heal_player`, which is the other half. Outside
                // the guard block, because nothing may call into a mod
                // with a lock held.
                if regained > 0.0 {
                    player_healed(&ctx, handle.id, regained);
                }
                let needs_report = {
                    let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                    state.vitals.needs_report()
                };
                if matches!(outcome, survival::Outcome::Changed) && needs_report {
                    report_vitals(&ctx, handle, outcome);
                }
            }

            // Both of these say the same thing to everyone, so both are
            // serialised once and fanned out as shared bytes rather
            // than bincoded again in every writer task.
            //
            split.mark(&ctx, crate::tick_split::TickPhase::Bodies);
            // **Silence on a hand-paced server is counted in its ticks**
            // (`heard_at_tick`). The ping goes out every `keepalive_every`
            // ticks and the silence was measured by the wall
            // (`PlayerHandle::idle_for`), which is one clock on a server
            // that ticks by the wall and two on one whose ticks are asked
            // for by a scenario's frames. A scenario's player standing still
            // says nothing between two pings (an unchanged transform is not
            // sent), so on a machine slow enough that a hundred ticks of
            // frames took more than `client_timeout_secs` of wall, the next
            // ping found them silent for thirty to fifty seconds and threw
            // them out. Nobody was online after that, so every animal was
            // forgotten (`Animals::forget_the_distant`), and the scenario's
            // client, which never hears it was kicked, went on looking at
            // where they had last been: `a_hunter_follows_a_deers_prints_...`
            // red in one run in six with four copies of it running at once,
            // as a deer that "stopped ten blocks off, in plain sight" -- and
            // thrown out in three runs of four, the rest of them after the
            // deer had already been found, which nothing noticed. In
            // ticks, the patience is what the docs above always said it was
            // -- the server's own running time -- and a client that stopped
            // asking for ticks and answering pings is still timed out by
            // the next client's frames.
            //
            // Rejected: the scenario sending its transform by the wall
            // whether or not it moved. It would keep this one harness alive
            // and leave the server measuring a hand-paced world's silence
            // by a clock that world does not run on; and the game's client
            // does not do it, which is what a scenario is meant to be.
            if ctx.pacer.is_some() {
                heard_at_tick.retain(|id, _| handles.iter().any(|h| h.id == *id));
                for handle in &handles {
                    let last = handle.last_heard();
                    let heard = heard_at_tick.entry(handle.id).or_insert((last, tick));
                    if heard.0 != last {
                        *heard = (last, tick);
                    }
                }
            }
            if tick.is_multiple_of(keepalive_every) {
                let ping = players::frame(&ServerMessage::Ping { nonce: tick });
                // The clock every `Pong` is measured against: a player's
                // ping, which a panel shows beside their name.
                ctx.admin.pinged(tick);
                for handle in &handles {
                    let silent = match heard_at_tick.get(&handle.id) {
                        Some(&(_, at)) => tick_duration.saturating_mul(u32::try_from(tick - at).unwrap_or(u32::MAX)),
                        None => handle.idle_for(),
                    };
                    if silent > client_timeout {
                        handle.request_kick(DisconnectReason::Timeout);
                    } else if let Some(ping) = &ping {
                        handle.send_raw(Arc::clone(ping));
                    }
                }
            }

            if tick.is_multiple_of(time_sync_every) {
                if let Some(sync) = players::frame(&ctx.clock.sync()) {
                    for handle in &handles {
                        handle.send_raw(Arc::clone(&sync));
                    }
                }
            }
        }

        split.mark(&ctx, crate::tick_split::TickPhase::Keepalive);
        let busy = started.elapsed();
        ctx.metrics
            .tick_busy_micros
            .fetch_add(busy.as_micros() as u64, Ordering::Relaxed);
        if busy > tick_duration {
            ctx.metrics.tick_overruns.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// **The prints of one tick**: every walking body's feet counted, the prints
/// they leave stamped, and -- once a fifth of a second -- the new ones sent to
/// the players who hold their chunks, one message each. See `logic::tracks`.
///
/// Who walks: a player on their feet on the ground -- not flying, swimming,
/// riding, rowing, sitting, asleep, down or dead -- in whatever their feet
/// are wearing; and every living animal on the ground, by its species and
/// how grown it is (`tracks::Gait::of`, which says no for a fish and for
/// every snake).
pub(crate) fn step_tracks(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>], dt: f32) {
    use logic::tracks::Mover;
    use primitive_shared::tracks::Gait;
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let wrap = ctx.world.wrap();
    let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).walkers();
    struct Person {
        id: PlayerId,
        feet: (f64, f64, f64),
        walking: bool,
        gait: Gait,
    }
    let people: Vec<Person> = handles
        .iter()
        .map(|handle| {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let shod = state.equipment.shod();
            let walking = state.on_ground
                && !state.flying
                && !state.swimming
                && state.riding.is_none()
                && state.aboard.is_none()
                && state.rowing.is_none()
                && state.sitting_on.is_none()
                && state.sleeping_in.is_none()
                && !state.vitals.is_dead()
                && !state.vitals.is_downed();
            Person { id: handle.id, feet: state.position, walking, gait: Gait::person(shod, state.equipment.snowshoes()) }
        })
        .collect();
    let block_at = |x: i32, y: i32, z: i32| ctx.world.cached_block(x, y, z);
    let mut tracks = ctx.tracks.lock().unwrap_or_else(|e| e.into_inner());
    tracks.wear(dt, weather);
    // On their feet, so the trail is laid round where they stand and not
    // round the spawn they are falling onto.
    if let Some(first) = people.first().filter(|p| p.walking) {
        tracks.lay_bench_trail(first.feet, wrap, block_at);
    }
    for person in &people {
        tracks.walk(Mover::Player(person.id), person.feet, dt, person.walking, Some(person.gait), wrap, block_at);
    }
    for animal in &animals {
        let gait = Gait::of(animal.species, animal.growth);
        tracks.walk(Mover::Animal(animal.id), animal.feet, dt, animal.on_ground, gait, wrap, block_at);
    }
    tracks.forget(|who| match who {
        Mover::Player(id) => people.iter().any(|p| p.id == *id),
        Mover::Animal(id) => animals.iter().any(|a| a.id == *id),
    });
    if !tracks.flush_due(dt) {
        return;
    }
    let batch = tracks.take_fresh();
    drop(tracks);
    // **Each player's share in one message**: the prints of every chunk it
    // holds, gathered across chunks before anything is sent.
    let mut shares: std::collections::HashMap<PlayerId, (Arc<players::PlayerHandle>, Vec<primitive_shared::tracks::Print>)> =
        std::collections::HashMap::new();
    for (pos, prints) in batch {
        for handle in ctx.registry.subscribers(pos) {
            shares.entry(handle.id).or_insert_with(|| (Arc::clone(&handle), Vec::new())).1.extend_from_slice(&prints);
        }
    }
    for (_, (handle, prints)) in shares {
        handle.send(ServerMessage::Tracks(prints));
    }
}

/// What [`Context::snow_held`] holds when the snow is the weather's.
pub const SNOW_NOT_HELD: u8 = u8::MAX;

/// The bit of [`Context::snow_held`] that says the depth is to be snowed
/// up to over a minute or two rather than laid at once
/// (`Snowfall::grow_to_depth`): what `PRIMITIVE_SNOW_LAYERS` asks for, and a
/// scenario's `hold_snow_depth` does not.
pub const SNOW_GROWS: u8 = 0x40;

/// **Holds the sky snowing for `PRIMITIVE_SNOW_LAYERS`, or hands it back**:
/// what `/weather rain` and `/weather auto` do, told to the fires, the pits,
/// the mods and every client the same way. Rain and not a storm: a storm is
/// the wind and the lightning as well, and the photograph is of snow.
pub(crate) fn hook_sky(ctx: &Arc<Context>, snowing: bool) {
    use primitive_shared::weather::Weather;
    let (weather, changed) = {
        let mut sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
        if snowing {
            (Weather::Rain, sky.set(Weather::Rain))
        } else {
            let before = sky.weather();
            sky.release();
            (sky.weather(), sky.weather() != before)
        }
    };
    say!(ctx.admin.log, 
        "[snow] {}",
        if snowing { "a snowfall over the players while the held snow grows" } else { "the held snow has grown; the sky is the weather's again" }
    );
    if changed {
        ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).set_weather(weather);
        ctx.pits.lock().unwrap_or_else(|e| e.into_inner()).set_weather(weather);
        weather_changed(ctx, weather);
        ctx.registry.broadcast(ServerMessage::WeatherSync { weather });
    }
}

/// **`PRIMITIVE_SNOW_LAYERS=<0..8>`**, read: the depth of fallen snow held
/// round the players (`logic::snowfall`'s module note), or
/// [`SNOW_NOT_HELD`] when it is unset or says nothing a depth can be.
/// Printed when used, as every hook that changes the world is: a world
/// photographed with it keeps the snow it laid when it saves.
pub(crate) fn snow_layers_from(raw: Option<&str>) -> u8 {
    let Some(raw) = raw else {
        return SNOW_NOT_HELD;
    };
    match raw.trim().parse::<u8>() {
        Ok(0) => {
            println!("[snow] PRIMITIVE_SNOW_LAYERS=0: the fallen snow round the players is cleared and kept off");
            0
        }
        Ok(eighths) if eighths <= primitive_shared::dig::SNOW_LAYERS => {
            println!(
                "[snow] PRIMITIVE_SNOW_LAYERS={eighths}: it snows round the players until the snow is {eighths} eighths deep, about {:.0} s, and is held there",
                crate::logic::snowfall::Snowfall::grown_after(eighths)
            );
            eighths | SNOW_GROWS
        }
        _ => {
            eprintln!("[snow] PRIMITIVE_SNOW_LAYERS={raw} is not a depth in eighths (0..8); ignored");
            SNOW_NOT_HELD
        }
    }
}

/// **`PRIMITIVE_SEASON_DAY=<day of the year>` opens a world on that day**:
/// `0..40`, the year's own days (`season`: spring 0..10, summer 10..20,
/// autumn 20..30, winter 30..40), the hour kept.
///
/// For the reason every hook in CLAUDE.md has one: a photograph of the year
/// (`engine::year` on the client) wants the same view on day 5, 15, 25 and
/// 35, and the year is twenty hours of play long. **The server's clock and
/// not the client's picture**, so a winter photographed is a winter -- the
/// snow line, the frost on the ponds, the cold -- and not a summer wearing
/// bare trees.
///
/// **Forward only**, to the next time the year comes round to that day:
/// a clock that ran backwards would hand everything that counts days -- a
/// crop, a drying rack, a herd's absence -- a negative age. It moves the
/// world's calendar for good when the world saves, so it is a tool for a
/// world kept for photographs, said so in CLAUDE.md, and printed when used.
pub(crate) fn on_the_season_day(world_time: f32, wanted: Option<&str>) -> f32 {
    let Some(raw) = wanted else {
        return world_time;
    };
    let Some(day) = raw.trim().parse::<f32>().ok().filter(|d| d.is_finite()) else {
        eprintln!("[season] PRIMITIVE_SEASON_DAY={raw} is not a day of the year (0..40); ignored");
        return world_time;
    };
    let (moved, ahead, wanted_day) = season_day_ahead(world_time, day);
    println!(
        "[season] PRIMITIVE_SEASON_DAY={raw}: the world's clock moved {ahead} day(s) on, to day {wanted_day} of the year ({})",
        primitive_shared::season::Season::at(moved).name()
    );
    moved
}

/// **Where the calendar lands for day `day` of the year**, forward only and
/// the hour kept: the arithmetic behind both `PRIMITIVE_SEASON_DAY` and the
/// operator's `/season`, one function so the two cannot disagree about what
/// "day 25" means. Answers the new world time, how many days on that was, and
/// the whole day of the year arrived at.
pub(crate) fn season_day_ahead(world_time: f32, day: f32) -> (f32, f32, f32) {
    let year = primitive_shared::season::YEAR_DAYS;
    let wanted_day = day.rem_euclid(year).floor();
    let today = primitive_shared::season::day_of_year(world_time).floor();
    let ahead = (wanted_day - today).rem_euclid(year);
    (world_time + ahead, ahead, wanted_day)
}

/// The world's own answer to "how good is the ground here, and how warm
/// is the air over it".
///
/// A struct rather than an `impl Soil for World`, because the trait
/// belongs to the growth mechanic and the world belongs to the server:
/// tying the two together directly would mean the mechanic could not be
/// tested without a generator, which is the thing the trait exists to
/// avoid. See `logic::growth::Soil`.
///
/// **The air is a player's air.** `climate::Ambient::of` is what a person
/// standing in that cell would be sampled at -- the biome's field with the
/// altitude in it, the season, the hour, the rain, a roof, a fire -- and a
/// crop reading anything else would be a second weather system that
/// disagreed with the first where a player can see both: a field that
/// froze on a night their own skin called mild.
pub(crate) struct WorldSoil<'a> {
    pub(crate) world: &'a Arc<World>,
    pub(crate) fires: &'a crate::logic::fire::Fires,
    pub(crate) world_days: f32,
    pub(crate) weather: primitive_shared::weather::Weather,
}

impl logic::growth::Soil for WorldSoil<'_> {
    fn growth_factor(&self, gx: i32, gz: i32) -> f32 {
        self.world.fertility_at(gx, gz).growth_factor()
    }

    fn air_c(&self, gx: i32, gy: i32, gz: i32) -> Option<f32> {
        // Asked of the cache first. `Ambient::of` answers a cell nobody
        // has loaded with a comfortable neutral, which is right for a
        // player a tick after a teleport and wrong for a crop: a field
        // nobody has loaded is not having a mild night, and a guess here
        // is a guess that decides whether it freezes.
        self.world.cached_block(gx, gy, gz)?;
        let centre = (gx as f32 + 0.5, gy as f32 + 0.5, gz as f32 + 0.5);
        Some(
            crate::logic::climate::Ambient::of(
                self.world,
                self.fires,
                centre,
                self.world_days,
                self.weather,
            )
            .temperature_c,
        )
    }
}

/// The cells that move on their own, one tick of them: the falling blocks,
/// then every registered mechanic (the water), and what both changed sent to
/// the players. Its own function so a test can run exactly the tick's cell
/// step against a real `Context` -- the water and the sand meet nowhere else.
pub(crate) fn step_cells(ctx: &Arc<Context>, tick: u64, dt: f32) {
    let (mut changes, entity_count) = {
        let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
        let changes = sim.step(&*ctx.world, dt);
        (changes, sim.entity_count())
    };
    // **Every cell the sand moved, told to whatever watches cells** -- the
    // water above all, before it steps on this same tick. A cell a column of
    // sand slides out of is a hole as much as one a player digs, and this
    // step used to send it to the clients and to nobody else: the water
    // never examines a cell it was not told about, so a pool or a river whose
    // bank of sand or gravel slid down when its foot was dug stood as a wall
    // of water beside the open cell for good -- "вода застревает и не
    // дотекает", and nothing short of an edit right beside it woke it again
    // (`a_pool_held_by_a_bank_of_sand_runs_into_the_cell_the_sand_slid_out_of`).
    // Every other path that writes the world -- the player's break, a felled
    // tree, the weather, an upheaval -- already calls `notify_mechanics`; the
    // tick's own sand was the one that did not. After the sand's lock is let
    // go, as everywhere (`Context::upheaval`).
    for change in &changes {
        notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    // ...and anything else registered, on the same tick and
    // into the same batch. Water is the one that ships; the
    // emptiness check keeps this to a lock and a length for a
    // server that has none.
    {
        // **Where the players are, once a second**, so a flow with
        // more to do than its budget spends it where somebody is
        // looking (`water::Water::nearest_first`). A second, because
        // a walk crosses a few blocks in it and the order only has
        // to be roughly right. Collected before the mechanics are
        // locked, so no player's lock is ever taken under theirs.
        let around: Option<Vec<(i32, i32, i32)>> = tick.is_multiple_of((ctx.settings.tick_rate_hz as u64).max(1)).then(|| {
            ctx.registry
                .handles()
                .iter()
                .map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (x.floor() as i32, y.floor() as i32, z.floor() as i32)
                })
                .collect()
        });
        let mut mechanics = ctx.mechanics.lock().unwrap_or_else(|e| e.into_inner());
        if !mechanics.is_empty() {
            if let Some(around) = around {
                mechanics.near(&around);
            }
            changes.extend(mechanics.step(&*ctx.world, dt));
        }
        // **A heap running water took goes downstream as the handfuls
        // it was** (`water::Carried`): put in the stream where it
        // stood, moving the way the water was, and the current does
        // the rest (`items::step_one`). Deleted, a trench bank washed
        // out was earth that went nowhere.
        let carried = mechanics.take_carried();
        let drowned = mechanics.take_drowned();
        drop(mechanics);
        // **A hearth the water rose to is wet inside** (`water`'s
        // `drowned`): the fuel in its slot, and whatever else in it gets wet
        // (`wet::gets_wet`), as a pack in a river is -- so a fire put out by
        // a flood does not catch again from the same sodden logs, and a
        // laid one does not catch at all until they have dried by another
        // fire (`wet::will_not_light`, which the strike already asks). The
        // fire map is told the cell changed, for a lit one the water put
        // out: the flow's own changes reach the clients and not it.
        for at in drowned {
            let wetted = ctx
                .chests
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .edit(at, |store| primitive_shared::wet::weather_inventory(store, primitive_shared::wet::PackWeather::Soak));
            if wetted {
                broadcast_chest_state(ctx, at);
            }
            ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(at.0, at.1, at.2);
        }
        if !carried.is_empty() {
            let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
            for heap in carried {
                let Some((handful, count)) = primitive_shared::build::handfuls_left(heap.block) else {
                    continue;
                };
                let centre = (heap.at.0 as f32 + 0.5, heap.at.1 as f32 + 0.25, heap.at.2 as f32 + 0.5);
                // A nudge the way the water goes, not its speed: a
                // spawn is a lob (`Items::spawn_worn`), and a
                // stream's two blocks a second as a lob threw the
                // earth out of the channel.
                let (vx, vz) = heap.velocity;
                let speed = (vx * vx + vz * vz).sqrt();
                let nudge = if speed > 0.0 { (vx / speed * 0.5, vz / speed * 0.5) } else { (0.0, 0.0) };
                items.spawn(
                    handful,
                    count,
                    primitive_shared::geometry::wide(centre),
                    (nudge.0, 0.0, nudge.1),
                    None,
                    Instant::now(),
                );
            }
        }
    }
    // A column of sand sliding away takes whatever was growing
    // on top of it. Done here rather than inside the simulation
    // because the simulation is about sand: it has no opinion on
    // plants, and giving it one would mean teaching it about
    // drops and inventories too.
    if !changes.is_empty() {
        let mut fallen = Vec::new();
        for change in &changes {
            fallen.extend(collapse_unsupported(
                ctx,
                change.global_x,
                change.global_y,
                change.global_z,
            ));
        }
        changes.extend(fallen);
    }
    ctx.metrics
        .falling_entities
        .store(entity_count as u64, Ordering::Relaxed);

    // **Moving water, for the beavers** (`animals::woods`): every cell
    // the flow just wrote that is still water. A river standing in its
    // bed writes nothing and is heard by nobody; a pond let out through
    // its bank writes a front of cells every step, and that front is
    // where the beavers go.
    let running: Vec<(i32, i32, i32)> = changes
        .iter()
        .filter(|c| primitive_shared::types::is_liquid(c.block_id))
        .map(|c| (c.global_x, c.global_y, c.global_z))
        .collect();
    if !running.is_empty() {
        ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).hear_running_water(running);
    }

    broadcast_changes(ctx, changes);
    // After the blocks have moved and before anything else reads
    // health: whoever a block fell through this tick is hurt now,
    // through the armour path. See `logic::collapse`.
    logic::collapse::crush_whoever_is_under(ctx);
}

#[cfg(test)]
#[path = "tick_water_tests.rs"]
mod water_tests;

#[cfg(test)]
mod tick_schedule_tests {
    use super::*;

    const PERIOD: Duration = Duration::from_millis(50);

    /// Runs the loop's arithmetic for `seconds` of wall, every wake coming
    /// `late(i)` after it was asked for and every tick costing a third of a
    /// millisecond, and counts the ticks.
    fn ticks_in(seconds: u64, late: impl Fn(usize) -> Duration) -> usize {
        let start = Instant::now();
        let end = start + Duration::from_secs(seconds);
        let mut schedule = TickSchedule::new(start, PERIOD);
        let mut now = start;
        let mut ran = 0;
        loop {
            // The loop asks to wake at `due`; a wake asked for in the past
            // is immediate, and either way the scheduler adds its lateness.
            now = now.max(schedule.due()) + late(ran);
            if now > end {
                return ran;
            }
            schedule.woke(now);
            ran += 1;
            now += Duration::from_micros(300);
        }
    }

    #[test]
    fn a_server_whose_every_wake_is_a_few_milliseconds_late_still_runs_twenty_ticks_a_second() {
        // The night check's machine: the thread handed back 3 to 15 ms late,
        // every time. Delay made that 12.5-17 ticks a second.
        let pattern = [3, 8, 15, 12, 5, 9, 15, 4];
        let ran = ticks_in(60, |i| Duration::from_millis(pattern[i % pattern.len()]));
        assert!((1190..=1200).contains(&ran), "{ran} ticks in a minute of late wakes, not 1200");
    }

    #[test]
    fn a_hitch_shorter_than_a_pause_is_made_up_and_does_not_shift_the_grid() {
        // Half a second lost once a second -- a machine paging, a burst of
        // somebody else's work -- and still twenty a second over a minute.
        let ran = ticks_in(60, |i| if i % 20 == 0 { Duration::from_millis(500) } else { Duration::ZERO });
        assert!((1190..=1200).contains(&ran), "{ran} ticks in a minute with a hitch a second, not 1200");
        let start = Instant::now();
        let mut schedule = TickSchedule::new(start, PERIOD);
        schedule.woke(start + PERIOD + Duration::from_millis(500));
        assert_eq!(schedule.due(), start + 2 * PERIOD, "a late tick moved the grid instead of being caught up");
    }

    #[test]
    fn a_night_asleep_is_not_caught_up_in_a_burst_of_ticks() {
        let start = Instant::now();
        let mut schedule = TickSchedule::new(start, PERIOD);
        let morning = start + Duration::from_secs(8 * 3600);
        schedule.woke(morning);
        assert_eq!(schedule.due(), morning + PERIOD, "the night was owed as ticks");
        // ...and a stall just past the pause line is the same.
        let mut schedule = TickSchedule::new(start, PERIOD);
        let after = start + PERIOD + PAUSE_GAP + PERIOD + Duration::from_millis(1);
        schedule.woke(after);
        assert_eq!(schedule.due(), after + PERIOD);
    }
}

/// What a whole tick costs, measured by running the real loop.
///
/// **The real `tick_loop`, not a list of the steps it calls.** Every step has
/// a benchmark of its own (`herd_of_a_hundred_and_twenty_animals_*`, the
/// water's reference spill), and none of them can say what the loop costs
/// with all of them in it plus the snapshots, the vitals and the locks
/// between -- which is the number a player feels as a server that keeps up or
/// does not. So this builds a context, puts one player and a full field of
/// animals on real terrain, lets the loop run for a few seconds at its own
/// rate, and reads `tick_busy_micros` back: the same counter `/stats` prints.
#[cfg(test)]
mod tick_cost {
    use super::*;
    use primitive_shared::animals::{Species, MAX_ANIMALS};

    /// ```text
    /// cargo test -p primitive_server --release --lib what_a_tick_costs -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "a measurement, not an assertion"]
    fn what_a_tick_costs() {
        for (label, animals) in [("nobody but the player", 0usize), ("a full field", MAX_ANIMALS)] {
            let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
            let (sx, _, sz) = ctx.world.spawn_point();
            let centre = ChunkPos::from_global(sx.floor() as i32, sz.floor() as i32).0;
            for dz in -3..=3 {
                for dx in -3..=3 {
                    let pos = ChunkPos::new(centre.x + dx, centre.z + dz);
                    ctx.world.insert(ctx.world.generate(pos));
                }
            }
            let ground = |x: i32, z: i32| -> f32 {
                (1..primitive_shared::types::CHUNK_SIZE_Y as i32)
                    .rev()
                    .find(|&y| ctx.world.cached_block(x, y, z).is_some_and(primitive_shared::types::is_collidable))
                    .map_or(80.0, |y| y as f32 + 1.0)
            };
            let feet = (sx, ground(sx.floor() as i32, sz.floor() as i32), sz);
            let (tx, rx) = tokio::sync::mpsc::channel(4096);
            let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
            // Kept alive, as `drinking_tests` does: a closed queue counts
            // every send as dropped, which is not the tick being measured.
            std::mem::forget((rx, chunk_rx));
            let handle = Arc::new(players::PlayerHandle::new(
                1,
                "measured".to_string(),
                "127.0.0.1:1".parse().unwrap(),
                tx,
                chunk_tx,
                10_000,
                primitive_shared::geometry::wide(feet),
                crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, primitive_shared::geometry::wide(feet)),
            ));
            assert!(ctx.registry.insert_unique(handle));
            {
                let mut herd = ctx.animals.lock().unwrap();
                for i in 0..animals {
                    let species = Species::ALL[i % Species::ALL.len()];
                    let (x, z) = (sx.floor() as i32 + (i % 8) as i32 * 4 - 16, sz.floor() as i32 + (i / 8) as i32 * 4 - 16);
                    herd.spawn(species, (x as f32 + 0.5, ground(x, z) + 0.1, z as f32 + 0.5));
                }
            }
            let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime");
            let (ticks, busy) = runtime.block_on(async {
                let looping = tokio::spawn(tick_loop(Arc::clone(&ctx)));
                tokio::time::sleep(Duration::from_secs(4)).await;
                ctx.request_shutdown();
                let _ = looping.await;
                (
                    ctx.metrics.ticks.load(Ordering::Relaxed),
                    ctx.metrics.tick_busy_micros.load(Ordering::Relaxed),
                )
            });
            println!(
                "[tick] {label}: {:.3} ms busy a tick over {ticks} ticks, {} animals alive at the end",
                busy as f64 / ticks.max(1) as f64 / 1000.0,
                ctx.animals.lock().unwrap().len()
            );
        }
    }
}

#[cfg(test)]
mod season_day_tests {
    use super::on_the_season_day;
    use primitive_shared::season::day_of_year;

    #[test]
    fn the_season_day_hook_moves_the_clock_forward_to_that_day_and_keeps_the_hour() {
        for start in [0.3_f32, 12.75, 47.5] {
            for wanted in [5.0_f32, 15.0, 22.0, 35.0] {
                let moved = on_the_season_day(start, Some(&wanted.to_string()));
                assert!(moved >= start, "day {wanted} from {start} went back to {moved}");
                assert!(moved - start < primitive_shared::season::YEAR_DAYS, "more than a year on");
                assert_eq!(day_of_year(moved).floor(), wanted, "from {start}");
                assert!((moved.fract() - start.fract()).abs() < 1e-3, "the hour moved");
            }
        }
        assert_eq!(on_the_season_day(3.25, None), 3.25);
        assert_eq!(on_the_season_day(3.25, Some("winter")), 3.25, "a word moved the clock");
    }
}
