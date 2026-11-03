//! The operator's hand and the door: the console, the commands typed
//! into it or into chat, the two things only an operator may do to a
//! player directly -- move them (`teleport`) and let them fly
//! (`set_flight`) -- and who is let in at all (passwords, operators, a
//! door shut or held by a plugin).
//!
//! `run_command` is public because the embedded server and the standalone
//! binary both run it, and a command that worked in one and not the other
//! would be the drift singleplayer exists to avoid.

use crate::*;

/// What is extending this server, for a client that asked.
///
/// **The same host state `/mods` prints, in columns rather than in
/// sentences** -- see `protocol::ExtensionList` for why a screen must
/// not be handed a console's lines to parse. The two renderings are
/// built one after the other from the same two locks, which is the only
/// arrangement in which they cannot disagree.
///
/// Whether this build *has* either loader is part of the answer, not
/// something the client is left to infer from an empty list. The
/// client's own embedded server is built with `default-features =
/// false` and therefore has neither, so "no mods" is the ordinary
/// singleplayer case and a screen that could only say "none installed"
/// would be lying about it every time.
pub fn extension_list(ctx: &Arc<Context>) -> primitive_shared::protocol::ExtensionList {
    // The `mut` is used only in the build that has a native loader.
    // One attribute rather than two copies of this function behind
    // `cfg`, which is how the two builds drift.
    #[allow(unused_mut)]
    let mut items = {
        let host = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner());
        host.catalogue()
    };
    #[cfg(feature = "mods")]
    let native_api = {
        let host = ctx.mods.lock().unwrap_or_else(|e| e.into_inner());
        items.extend(host.catalogue());
        Some((
            primitive_modapi::API_VERSION.major,
            primitive_modapi::API_VERSION.minor,
        ))
    };
    #[cfg(not(feature = "mods"))]
    let native_api = None;

    primitive_shared::protocol::ExtensionList {
        native_api,
        scripts_supported: cfg!(feature = "plugins"),
        items,
    }
}

/// Runs a parsed command's effect and returns the lines to show whoever
/// asked. Shared by the console and by chat commands, so `/list` can't
/// mean two different things depending on where it was typed.
pub fn run_command(
    ctx: &Arc<Context>,
    line: &str,
    permission: commands::Permission,
    caller: Option<PlayerId>,
) -> Vec<String> {
    use commands::{authorize, parse, Response};

    let command = match parse(line) {
        Ok(command) => command,
        Err(commands::ParseError::Unknown(name)) => {
            // Unknown commands are offered to the plugins before being
            // reported as a mistake -- that's how a plugin adds `/home`
            // or `/kit` without touching the server's own command table.
            let args: Vec<String> = line
                .trim_start_matches('/')
                .split_whitespace()
                .skip(1)
                .map(|s| s.to_string())
                .collect();
            let handled = fire_plugin_hook(
                ctx,
                "on_command",
                vec![
                    plugins::Value::Int(caller.unwrap_or(0) as i64),
                    plugins::Value::Text(name.clone()),
                    plugins::Value::List(args.into_iter().map(plugins::Value::Text).collect()),
                ],
                None,
            );
            // A plugin signals "I handled this" by returning false, the
            // same convention the cancellable hooks use.
            if !handled {
                return Vec::new();
            }
            return vec![commands::ParseError::Unknown(name).to_string()];
        }
        Err(e) => return vec![e.to_string()],
    };

    match authorize(command, permission, caller) {
        // **A world of one's own says where the switch is.** Its player is
        // refused only because its owner left «команды и тестирование»
        // off (`RunOptions::local_world`), and "operator-only" on its own
        // reads as a rule of somebody else's server. The refusal keeps its
        // words: the give page recognises one by them.
        Response::Denied(reason) if ctx.options.local_world && !ctx.options.local_operator => {
            vec![format!("{reason} -- turn on \"commands and testing\" in this world's settings")]
        }
        Response::Denied(reason) => vec![reason],

        Response::Reply(lines) => match lines.first().map(|s| s.as_str()) {
            Some("__LIST__") => {
                let handles = ctx.registry.handles();
                if handles.is_empty() {
                    return vec!["nobody is online".to_string()];
                }
                let mut out = vec![format!(
                    "{} player(s) online (peak {}):",
                    handles.len(),
                    ctx.registry.peak_players()
                )];
                // **Where, for an operator only.** A player's `/list` used to
                // carry every position to a tenth of a block -- a live map of
                // everybody, for a game whose whole design is that the world
                // is found by walking it, and on a server where a player
                // found is a player robbed.
                let operator = permission == commands::Permission::Operator;
                for handle in handles {
                    if !operator {
                        out.push(format!("  {}", handle.username));
                        continue;
                    }
                    let state = handle.player_state();
                    out.push(format!(
                        "  #{} {} at ({:.1}, {:.1}, {:.1})",
                        handle.id, handle.username, state.x, state.y, state.z
                    ));
                    // The identity their things are filed under, which
                    // is the number an operator needs when a name is
                    // ambiguous or has been changed.
                    if let Some(uuid) = handle.uuid {
                        out.push(format!("       {uuid}"));
                    }
                }
                out
            }

            // Everyone the server has ever seen, online or not: names,
            // identities, and where each of them left off.
            Some("__PROFILES__") => {
                let profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
                let all = profiles.all();
                if all.is_empty() {
                    return vec!["nobody has ever played here".to_string()];
                }
                let online: std::collections::HashSet<crate::logic::profiles::Uuid> = ctx
                    .registry
                    .handles()
                    .iter()
                    .filter_map(|h| h.uuid)
                    .collect();
                let mut out = vec![format!("{} known player(s):", all.len())];
                for profile in all {
                    out.push(format!(
                        "  {} {} -- {} join(s), left at ({:.0}, {:.0}, {:.0}), {} item(s){}",
                        profile.uuid,
                        profile.username,
                        profile.joins,
                        profile.position.0,
                        profile.position.1,
                        profile.position.2,
                        profile.inventory.total_items(),
                        if online.contains(&profile.uuid) { ", online" } else { "" },
                    ));
                }
                out
            }

            Some("__STATS__") => {
                let m = &ctx.metrics;
                let uptime = ctx.started.elapsed().as_secs();
                let world = ctx.world.stats();
                // **The stats line, once, on demand** -- the one that is no
                // longer printed on its own clock (`stats_loop`): measured
                // from the loop's last look, or from the start.
                let line = {
                    let mark = ctx.admin.stats_mark.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let (since, previous) = mark.unwrap_or((ctx.started, Snapshotted::default()));
                    stats_line(ctx, &previous, &Snapshotted::capture(ctx), since.elapsed().as_secs_f32())
                };
                vec![
                    line,
                    format!(
                        "uptime {}h{:02}m{:02}s | players {} (peak {})",
                        uptime / 3600,
                        (uptime % 3600) / 60,
                        uptime % 60,
                        ctx.registry.len(),
                        ctx.registry.peak_players()
                    ),
                    format!(
                        "ticks {} (overruns {}) | messages in {} | chunks sent {} | edits {}",
                        m.ticks.load(Ordering::Relaxed),
                        m.tick_overruns.load(Ordering::Relaxed),
                        m.messages_in.load(Ordering::Relaxed),
                        m.chunks_sent.load(Ordering::Relaxed),
                        m.block_edits.load(Ordering::Relaxed),
                    ),
                    format!(
                        "cached chunks {} | edited blocks {} | anti-cheat flags {} | kicks {}",
                        world.cached_chunks,
                        world.edited_blocks,
                        m.anticheat_flags.load(Ordering::Relaxed),
                        m.kicks.load(Ordering::Relaxed),
                    ),
                    {
                        let sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
                        format!(
                            "falling blocks: {} landed, {} in the air, {} cells queued",
                            sim.dropped(),
                            sim.entity_count(),
                            sim.pending()
                        )
                    },
                    {
                        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
                        let (spawned, killed, forgotten) = animals.stats();
                        format!(
                            "animals: {} alive, {spawned} spawned, {killed} killed,                              {forgotten} forgotten",
                            animals.len()
                        )
                    },
                    {
                        let fires = ctx.fires.lock().unwrap_or_else(|e| e.into_inner());
                        let growth = ctx.growth.lock().unwrap_or_else(|e| e.into_inner());
                        format!(
                            "fires: {} burning | bushes: {} ripening | weather: {}",
                            fires.len(),
                            growth.ripening(),
                            ctx.sky
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .weather()
                                .name()
                        )
                    },
                    {
                        let g = ctx.chunks.stats();
                        format!(
                            "terrain: {} thread(s), {} queued, {} in flight, {} made,                              {} shared, {} dropped",
                            g.workers, g.queued, g.in_flight, g.generated, g.deduplicated, g.dropped
                        )
                    },
                    {
                        // A queue that is growing rather than draining is
                        // the one failure mode a cell mechanic has, and
                        // it is invisible unless something says so.
                        let mut mechanics = ctx.mechanics.lock().unwrap_or_else(|e| e.into_inner());
                        mechanics.reports().join(" | ")
                    },
                ]
            }

            Some("__BANS__") => {
                let bans = ctx.admin.bans.lock().unwrap_or_else(|e| e.into_inner()).list();
                if bans.is_empty() {
                    return vec!["nobody is banned".to_string()];
                }
                let mut out = vec![format!("{} name(s) refused at the door:", bans.len())];
                out.extend(bans.into_iter().map(|b| format!("  {} -- {}", b.username, b.reason)));
                out
            }

            Some("__BACKUPS__") => {
                let Some(dir) = &ctx.world_dir else {
                    return vec!["persistence is disabled (world_dir is empty)".to_string()];
                };
                let list = admin::backups(dir);
                if list.is_empty() {
                    return vec![format!("no backups in {}", admin::backup_root(dir).display())];
                }
                let mut out = vec![format!("{} backup(s) in {}:", list.len(), admin::backup_root(dir).display())];
                out.extend(list.into_iter().map(|b| format!("  {} ({} KiB)", b.name, b.bytes / 1024)));
                out
            }

            // What is extending this server, both kinds together. See
            // `commands::Command::Extensions` for why it is one command.
            Some("__EXTENSIONS__") => {
                let mut out = Vec::new();
                {
                    let host = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner());
                    // Rendered by the host rather than walked here: in a
                    // build without the scripting engine there is no
                    // `Plugin` type to walk, and this call site is
                    // compiled into both. See `PluginHost::describe`.
                    let all = host.describe();
                    out.push(format!(
                        "{} plugin(s), {} active:",
                        all.len(),
                        host.active_count()
                    ));
                    for line in all {
                        out.push(format!("  {line}"));
                    }
                }
                #[cfg(feature = "mods")]
                {
                    let host = ctx.mods.lock().unwrap_or_else(|e| e.into_inner());
                    let all = host.describe();
                    out.push(format!(
                        "{} mod(s), {} active (API {}):",
                        all.len(),
                        host.active_count(),
                        primitive_modapi::API_VERSION
                    ));
                    for line in all {
                        out.push(format!("  {line}"));
                    }
                    let commands = host.commands();
                    if !commands.is_empty() {
                        out.push("commands claimed by mods:".to_string());
                        for (name, help) in commands {
                            out.push(format!("  /{name} -- {help}"));
                        }
                    }
                }
                #[cfg(not(feature = "mods"))]
                out.push("this build has no native mod loader".to_string());
                out
            }

            Some("__TIME__") => {
                let t = ctx.clock.time_of_day();
                let minutes = (t * 24.0 * 60.0) as u32;
                vec![format!(
                    "time of day {:.3} ({:02}:{:02}), full day = {:.0}s",
                    t,
                    minutes / 60,
                    minutes % 60,
                    ctx.clock.day_length_seconds()
                )]
            }

            Some("__WEATHER__") => {
                let sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
                let held = if sky.is_held() { " (held by an operator)" } else { "" };
                vec![format!(
                    "weather: {}{held}, next roll in {:.0}s",
                    sky.weather().name(),
                    sky.remaining().max(0.0)
                )]
            }

            Some("__DROUGHT__") => {
                let day = ctx.clock.world_days();
                let drought = ctx.world.drought();
                let here = caller.and_then(|id| ctx.registry.get(id)).map(|handle| {
                    let (x, y, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (x.floor() as i32, y.floor() as i32, z.floor() as i32)
                });
                let mut said = Vec::new();
                if let Some(held) = drought.held {
                    said.push(format!("a drought of {held:.2} is held everywhere by an operator"));
                }
                match primitive_shared::drought::spell_at(drought.seed, day) {
                    Some(spell) => said.push(format!(
                        "a dry spell of {:.2} is over the world until day {:.1}",
                        spell.strength,
                        spell.end() + 1.0
                    )),
                    None => {
                        let next = primitive_shared::drought::spell(drought.seed, primitive_shared::drought::year_of(day))
                            .filter(|s| s.start > day)
                            .or_else(|| primitive_shared::drought::spell(drought.seed, primitive_shared::drought::year_of(day) + 1));
                        said.push(match next {
                            Some(s) => format!("no dry spell now; the next is due on day {:.1}", s.start + 1.0),
                            None => "no dry spell now, and none due this year or next".to_string(),
                        });
                    }
                }
                if let Some((x, y, z)) = here {
                    let (t, h) = ctx.world.climate_at(x, y, z);
                    let severity = ctx.world.drought_at(x, y, z);
                    said.push(format!(
                        "here: dryness {:.2}, drought {:.2} ({:?})",
                        primitive_shared::drought::dryness_in(ctx.world.biome_at(x, z), t, h),
                        severity,
                        primitive_shared::drought::Stage::of(severity)
                    ));
                }
                said
            }

            Some("__EVENTS__") => {
                let upheaval = ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner());
                let mut said = vec![format!(
                    "the ground moves on its own: {} (from {}); the hills are {:.0}% soaked; {} warning(s) standing",
                    upheaval.frequency().name(),
                    upheaval.frequency_source(),
                    upheaval.soak() * 100.0,
                    upheaval.standing().len()
                )];
                for (kind, at, due) in upheaval.standing() {
                    said.push(format!("  {} at ({}, {}, {}) due on day {:.2}", kind.name(), at.0, at.1, at.2, due + 1.0));
                }
                said
            }

            Some("__WHERE__") => match caller.and_then(|id| ctx.registry.get(id)) {
                Some(handle) => {
                    let s = handle.player_state();
                    vec![format!("you are at ({:.2}, {:.2}, {:.2})", s.x, s.y, s.z)]
                }
                None => vec!["you are not online".to_string()],
            },

            _ => lines,
        },

        Response::Broadcast(text) => {
            if ctx.options.logging {
                say!(ctx.admin.log, "[server] {text}");
            }
            ctx.registry.broadcast(ServerMessage::Chat {
                from: None,
                username: "server".to_string(),
                text: text.clone(),
            });
            vec![format!("broadcast: {text}")]
        }

        // The `PRIMITIVE_SEASON_DAY` hook, while the world runs: the same
        // arithmetic (`season_day_ahead`), the clock moved on as a night slept
        // through moves it, and every client told at once. Saved with the
        // world like any other day, by the save that writes the clock.
        Response::SetSeasonDay(day) => {
            let (moved, ahead, wanted_day) = season_day_ahead(ctx.clock.world_days(), day);
            ctx.clock.set_world_days(moved);
            time_changed(ctx, ctx.clock.time_of_day());
            ctx.registry.broadcast(ctx.clock.sync());
            vec![format!(
                "the world's clock moved {ahead} day(s) on, to day {wanted_day} of the year ({})",
                primitive_shared::season::Season::at(moved).name()
            )]
        }

        Response::SetTime(t) => {
            ctx.clock.set_time_of_day(t);
            // **Somebody moved the sun**, which is what
            // `Event::TimeChanged` means -- as opposed to time passing,
            // which is every tick and is `Event::Tick`. Fired here as
            // well as in the mod API's own `set_time_of_day`, because a
            // mod watching for the hour being changed should not care
            // which of the two did it.
            time_changed(ctx, t);
            // Push it immediately rather than waiting for the periodic
            // sync, so `/time night` looks instant.
            ctx.registry.broadcast(ctx.clock.sync());
            vec![format!("time of day set to {t:.3}")]
        }

        Response::Quake { at, strength } => {
            let epicentre = match at {
                Some(column) => column,
                None => {
                    let Some(handle) = caller.and_then(|id| ctx.registry.get(id)) else {
                        return vec!["you are not online".to_string()];
                    };
                    let (x, _, z) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    (x.floor() as i32, z.floor() as i32)
                }
            };
            quake_at(ctx, epicentre, strength);
            vec![format!("the ground rumbles at ({}, {}): a quake of {strength:.1} in twelve seconds", epicentre.0, epicentre.1)]
        }

        Response::SetDrought(held) => {
            ctx.world.hold_drought(held);
            match held {
                Some(s) => vec![format!("a drought of {s:.2} held everywhere")],
                None => vec!["the summers are the seed's again".to_string()],
            }
        }

        Response::SetEvents(frequency) => {
            ctx.upheaval.lock().unwrap_or_else(|e| e.into_inner()).set_frequency(frequency);
            vec![format!("the ground moves on its own: {}", frequency.name())]
        }

        Response::SetWeather(wanted) => {
            let (weather, changed) = {
                let mut sky = ctx.sky.lock().unwrap_or_else(|e| e.into_inner());
                match wanted {
                    Some(weather) => (weather, sky.set(weather)),
                    None => {
                        sky.release();
                        (sky.weather(), false)
                    }
                }
            };
            if changed {
                // Pushed immediately rather than waiting for the sky to
                // change on its own, so `/weather storm` looks instant.
                ctx.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .set_weather(weather);
                ctx.pits
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .set_weather(weather);
                // ...and the mods, with the fire map's lock let go.
                weather_changed(ctx, weather);
                ctx.registry.broadcast(ServerMessage::WeatherSync { weather });
            }
            match wanted {
                Some(_) => vec![format!("weather set to {}", weather.name())],
                None => vec![format!(
                    "weather is {} again and left to the world",
                    weather.name()
                )],
            }
        }

        Response::TeleportSelf { x, y, z } => match caller.and_then(|id| ctx.registry.get(id)) {
            Some(handle) => {
                teleport(&handle, x, y, z, "teleported");
                vec![format!("teleported to ({x:.1}, {y:.1}, {z:.1})")]
            }
            None => vec!["you are not online".to_string()],
        },

        Response::TeleportSelfToSpawn => match caller.and_then(|id| ctx.registry.get(id)) {
            Some(handle) => {
                let (x, y, z) = ctx.world.spawn_point();
                teleport(&handle, x, y, z, "returned to spawn");
                vec!["teleported to spawn".to_string()]
            }
            None => vec!["you are not online".to_string()],
        },

        // **A bolt, now**, because a bolt cannot be waited for: see
        // `Command::Lightning`. The column form strikes the top of that
        // column whatever the sky is doing; the bare form asks the storm
        // where it would have put one near the caller, which is the same
        // draw a real bolt goes through, metal and all.
        Response::Lightning { at } => {
            let where_it_went = match at {
                Some((gx, gz)) => {
                    let top = (0..primitive_shared::types::CHUNK_SIZE_Y as i32)
                        .rev()
                        .find(|&y| {
                            ctx.world
                                .cached_block(gx, y, gz)
                                .is_some_and(|block| !primitive_shared::types::is_air(block))
                        })
                        .map(|y| (gx, y, gz));
                    top.or_else(|| {
                        // Nothing loaded there: strike the generator's
                        // own surface rather than refusing, so a
                        // scenario can aim at a column it has only just
                        // written.
                        Some((gx, ctx.world.height_at(gx, gz), gz))
                    })
                }
                None => {
                    let Some(handle) = caller.and_then(|id| ctx.registry.get(id)) else {
                        return vec!["you are not online".to_string()];
                    };
                    let (feet, metal) = {
                        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                        let held = state.inventory.block_in(state.selected_slot);
                        (
                            (state.position.0 as f32, state.position.1 as f32, state.position.2 as f32),
                            matches!(
                                primitive_shared::types::tool_tier(held),
                                primitive_shared::blocks::Tier::Copper
                                    | primitive_shared::blocks::Tier::Bronze
                                    | primitive_shared::blocks::Tier::Iron
                            ),
                        )
                    };
                    let mut storm = ctx.storm.lock().unwrap_or_else(|e| e.into_inner());
                    storm.draw(&*ctx.world, feet, metal)
                }
            };
            let Some(at) = where_it_went else {
                return vec!["nothing near you for a bolt to hit".to_string()];
            };
            strike(ctx, at);
            vec![format!("lightning struck ({}, {}, {})", at.0, at.1, at.2)]
        }

        // **The nearest chunk of a named biome, and the ground in it.**
        //
        // Three things can go wrong and each is answered with what the
        // caller needs next rather than with "usage": a name nobody
        // recognises comes back with the list of names, a biome that is
        // not within the search comes back with how far it looked (so
        // the answer reads as "not near here" rather than "no such
        // place"), and a chunk with no room in its middle column is
        // handled by `safe_position`, which is the same function a
        // player's own saved position goes through on joining.
        Response::TeleportSelfToBiome { biome } => {
            let Some(handle) = caller.and_then(|id| ctx.registry.get(id)) else {
                return vec!["you are not online".to_string()];
            };
            let Some(wanted) = primitive_shared::worldgen::Biome::parse(&biome) else {
                let names: Vec<&str> = primitive_shared::worldgen::Biome::ALL
                    .iter()
                    .map(|b| b.name())
                    .collect();
                return vec![
                    format!("no biome called '{biome}'"),
                    format!("try one of: {}", names.join(", ")),
                ];
            };
            let side = primitive_shared::types::CHUNK_SIZE_X as i32;
            let from = handle.player_state();
            let from_chunk = (
                (from.x.floor() as i32).div_euclid(side),
                (from.z.floor() as i32).div_euclid(side),
            );
            // The middle column of a chunk, which is what the search
            // itself tests. Asking the generator rather than the loaded
            // world: `biome_at` is noise and a pure function of the
            // seed, so looking a kilometre away generates nothing.
            let found = commands::nearest_biome(from_chunk, wanted, |cx, cz| {
                ctx.world.biome_at(cx * side + side / 2, cz * side + side / 2)
            });
            let Some((chunk, rings)) = found else {
                return vec![format!(
                    "no {} within {} chunks ({} blocks) of here",
                    wanted.name(),
                    commands::BIOME_SEARCH_CHUNKS,
                    commands::BIOME_SEARCH_CHUNKS * side
                )];
            };
            let (gx, gz) = (chunk.0 * side + side / 2, chunk.1 * side + side / 2);
            // **Where a player would stand in that column**, which is the
            // question the spawn point asks and not the generator's
            // height plus one: the generator's height is the ground, and
            // a tuft, a lip of snow or a fallen log is standing on it.
            // Plus one put them inside the turf, stuck.
            let (x, y, z) = (
                f64::from(gx) + 0.5,
                f64::from(ctx.world.standing_height(gx, gz)),
                f64::from(gz) + 0.5,
            );
            teleport(&handle, x, y, z, "teleported");
            vec![format!(
                "teleported to {} at ({x:.0}, {y:.0}, {z:.0}), {} chunks away",
                wanted.name(),
                rings
            )]
        }

        Response::Give { block, count } => {
            let Some(handle) = caller.and_then(|id| ctx.registry.get(id)) else {
                return vec!["you are not online".to_string()];
            };
            // Named the way the game names it, so `/give cobblestone`
            // works and `/give 11` is not a thing anyone has to know.
            // ...and a block a Rust mod added by the name it gave it: the
            // game's list is a constant and cannot know it (`rustmod`).
            let found = primitive_shared::types::ALL_BLOCK_IDS
                .iter()
                .find(|&&(_, name)| name == block)
                .map(|&(id, _)| id)
                .or_else(|| primitive_shared::rustmod::mod_block_named(&block));
            let Some(id) = found else {
                return vec![format!("no block called '{block}'")];
            };
            // **`/give campfire_lit` gives a campfire.** A passing state is a
            // picture of a fire in a pack (`types::is_passing_state`), so the
            // command hands over the thing it is a state of, and says so by
            // printing that thing's name; a state that is no thing at all (a
            // burning wall) is refused the way an unknown name is, because
            // to the pack it is one.
            let Some(id) = primitive_shared::types::carried_form(id) else {
                return vec![format!("no block called '{block}'")];
            };
            let name = primitive_shared::types::block_name(id);
            // Bounded: this is the one command that makes something out
            // of nothing, and a typo with an extra zero should not be a
            // pack that takes a minute to sort out.
            let count = count.clamp(1, primitive_shared::inventory::MAX_STACK);
            let left = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let left = state.inventory.add(id, count);
                state.inventory_dirty = true;
                left
            };
            send_inventory(&handle);
            if left > 0 {
                vec![format!("gave {} {name}, {left} would not fit", count - left)]
            } else {
                vec![format!("gave {count} {name}")]
            }
        }

        Response::Kick { username, reason } => {
            let target = ctx
                .registry
                .handles()
                .into_iter()
                .find(|h| h.username.eq_ignore_ascii_case(&username));
            match target {
                Some(handle) => {
                    handle.request_kick(DisconnectReason::Other(reason.clone()));
                    ctx.metrics.kicks.fetch_add(1, Ordering::Relaxed);
                    vec![format!("kicked {} ({reason})", handle.username)]
                }
                None => vec![format!("no player called '{username}' is online")],
            }
        }

        Response::SetOperator { username, operator } => {
            use crate::logic::profiles::OperatorChange;

            // By profile and not by connection: promoting someone who is
            // not here is the ordinary case, and requiring them to be
            // online would mean an operator has to wait for the person
            // they are trying to give the keys to.
            // **No operator without a password.** An operator record is
            // believed only for a session that proved its name
            // (`profile_says_operator`), so promoting a name nobody can prove
            // is a promotion that does nothing -- and on a server with the
            // login plugin, a name with no password is offered "choose one"
            // to whoever arrives first. Said, with the way through, rather
            // than done and left to fail later. Not in a world of one's own,
            // where every player is an operator already and nobody has one.
            if operator && !ctx.options.local_operator && !ctx.credentials.has_password(&username) {
                let known = ctx
                    .profiles
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(crate::logic::profiles::Uuid::of_name(&username))
                    .is_some();
                return vec![if known {
                    format!(
                        "{username} has no password, and an operator without one is an operator                          for whoever types the name: they must choose a password first (the login                          plugin asks for one at the door), then /op them"
                    )
                } else {
                    format!("no player called '{username}' has ever played here")
                }];
            }
            let change = {
                let mut profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
                profiles.set_operator(&username, operator)
            };
            let name = match &change {
                OperatorChange::Changed { username } | OperatorChange::Unchanged { username } => {
                    username.clone()
                }
                OperatorChange::NoSuchPlayer => username.clone(),
            };
            match change {
                // Said rather than done silently: an operator who typed
                // `/op alice` and got nothing back would reasonably
                // assume it worked, and the difference matters when the
                // name was a typo for someone else's.
                OperatorChange::NoSuchPlayer => {
                    vec![format!("no player called '{name}' has ever played here")]
                }
                OperatorChange::Unchanged { .. } => vec![if operator {
                    format!("{name} is already an operator")
                } else {
                    format!("{name} is not an operator")
                }],
                OperatorChange::Changed { .. } => {
                    // Flushed now rather than at the next autosave. Every
                    // other profile field describes where a player was
                    // standing, and losing a few minutes of that to a
                    // crash is a nuisance; losing the fact that somebody
                    // is an operator is the kind of thing nobody notices
                    // until they need it.
                    if let Some(dir) = ctx.world_dir.clone() {
                        if let Err(e) = stores::profiles(ctx, &dir, stores::Occasion::Command) {
                            say!(err ctx.admin.log, "[players] save failed: {e}");
                        }
                    }
                    // The other party hears about it too. Being quietly
                    // promoted and finding out by guessing is no way to
                    // learn you have the run of the server; being quietly
                    // demoted and finding out by being refused is worse.
                    if let Some(handle) = ctx
                        .registry
                        .handles()
                        .into_iter()
                        .find(|h| h.username.eq_ignore_ascii_case(&name))
                    {
                        handle.send(ServerMessage::Chat {
                            from: None,
                            username: "server".to_string(),
                            text: if operator {
                                "you are now an operator".to_string()
                            } else {
                                "you are no longer an operator".to_string()
                            },
                        });
                    }
                    vec![if operator {
                        format!("{name} is now an operator")
                    } else {
                        format!("{name} is no longer an operator")
                    }]
                }
            }
        }

        Response::ForgetDevices { username } => {
            let name = match username {
                Some(name) => name,
                None => match caller.and_then(|id| ctx.registry.get(id)) {
                    Some(handle) => handle.username.clone(),
                    None => return vec!["nobody to forget the devices of".to_string()],
                },
            };
            let count = ctx.credentials.forget_devices(&name);
            vec![match count {
                0 => format!("{name} has no remembered devices"),
                1 => format!("forgot 1 device of {name}; it will be asked for the password again"),
                n => format!("forgot {n} devices of {name}; each will be asked for the password again"),
            }]
        }

        Response::ResetPassword { username } => {
            if ctx.credentials.clear(&username) {
                vec![format!(
                    "{username} has no password now; whoever logs in as {username} next chooses one"
                )]
            } else {
                vec![format!("{username} had no password")]
            }
        }

        // Everything, not just the blocks. An operator types this
        // before doing something they might have to recover from, and
        // the one thing it must not do is leave the chests and the packs
        // behind -- see `save_everything`.
        Response::Save => match &ctx.world_dir {
            Some(dir) => save_everything(ctx, dir, stores::Occasion::Command),
            None => vec!["persistence is disabled (world_dir is empty)".to_string()],
        },

        Response::Ban { username, reason } => {
            let written = ctx.admin.bans.lock().unwrap_or_else(|e| e.into_inner()).ban(&username, &reason);
            let mut said = vec![match written {
                Ok(true) => format!("{username} is banned ({reason})"),
                Ok(false) => format!("{username} was banned already; the reason is now: {reason}"),
                // Still banned for as long as this server runs: the list in
                // memory changed, only the file did not.
                Err(e) => format!("{username} is banned until the server stops, but {} could not be written: {e}", admin::BANS_FILE),
            }];
            if let Some(handle) =
                ctx.registry.handles().into_iter().find(|h| h.username.eq_ignore_ascii_case(&username))
            {
                handle.request_kick(DisconnectReason::Banned);
                ctx.metrics.kicks.fetch_add(1, Ordering::Relaxed);
                said.push(format!("{} was online and is sent away", handle.username));
            }
            said
        }

        Response::Unban { username } => {
            match ctx.admin.bans.lock().unwrap_or_else(|e| e.into_inner()).unban(&username) {
                Ok(true) => vec![format!("{username} may come in again")],
                Ok(false) => vec![format!("{username} was not banned")],
                Err(e) => vec![format!("{username} may come in again, but {} could not be written: {e}", admin::BANS_FILE)],
            }
        }

        Response::TeleportPlayer { username, to } => {
            let find = |name: &str| ctx.registry.handles().into_iter().find(|h| h.username.eq_ignore_ascii_case(name));
            let Some(handle) = find(&username) else {
                return vec![format!("no player called '{username}' is online")];
            };
            match to {
                commands::TeleportTo::Place { x, y, z } => {
                    teleport(&handle, x, y, z, "moved by an operator");
                    vec![format!("moved {} to ({x:.1}, {y:.1}, {z:.1})", handle.username)]
                }
                commands::TeleportTo::Player(other) => {
                    let Some(target) = find(&other) else {
                        return vec![format!("no player called '{other}' is online")];
                    };
                    let at = target.state.lock().unwrap_or_else(|e| e.into_inner()).position;
                    teleport(&handle, at.0, at.1, at.2, "moved by an operator");
                    vec![format!("moved {} to {}", handle.username, target.username)]
                }
            }
        }

        Response::Backup { name } => match &ctx.world_dir {
            None => vec!["persistence is disabled (world_dir is empty)".to_string()],
            Some(dir) => {
                let name = name.unwrap_or_else(admin::backup_name_now);
                if !admin::valid_backup_name(&name) {
                    return vec![format!("'{name}' cannot be a backup's name: letters, digits, '-', '_' and '.' only")];
                }
                backup_everything(ctx, dir, &name)
            }
        },

        Response::Restore { name } => match &ctx.world_dir {
            None => vec!["persistence is disabled (world_dir is empty)".to_string()],
            Some(dir) => match admin::schedule_restore(dir, &name) {
                Ok(line) | Err(line) => vec![line],
            },
        },

        Response::Reload { plugin } => {
            let said = ctx.plugins.lock().unwrap_or_else(|e| e.into_inner()).reload(&plugin);
            vec![match said {
                Ok(line) | Err(line) => line,
            }]
        }

        // **A world inside the game is not stopped from its chat.** It
        // used to be: the embedded server shut down, the client kept
        // drawing the last world it had been sent, and the player walked
        // about a picture nothing answered any more -- no blocks broke,
        // nothing saved after that, and only the pause menu got them out.
        // Leaving a world of one's own is "leave to the menu", which saves
        // and stops the server in the right order; `/stop` stays for the
        // standalone server, where it is the only way to stop one.
        Response::Stop if ctx.options.local_world => {
            vec!["a world in the game is left from the pause menu (Esc): /stop is for servers".to_string()]
        }
        Response::Stop => {
            ctx.request_shutdown();
            vec!["shutting down".to_string()]
        }
    }
}

/// Grants or withdraws flight for one player.
///
/// **The one place in the server that turns it on**, so there is one
/// place where the three things that have to happen together do:
///
/// * the runtime state, which is what the fall tracker reads;
/// * the anti-cheat, which otherwise starts flagging a player for doing
///   exactly what it was just told they may do;
/// * the client, which is the only side that can actually stop applying
///   gravity.
///
/// Any two of those without the third is a bug with a distinctive shape:
/// forget the anti-cheat and the player is kicked for flying; forget the
/// client and nothing happens at all; forget the state and they take
/// fall damage for hovering.
///
/// Idempotent: granting flight to somebody already flying at the same
/// speed re-sends nothing. That matters because the natural way to write
/// a mod is to assert the state every tick.
///
/// **Behind the `mods` feature, because that is the only thing that
/// calls it.** Nothing in the game grants flight on its own -- there is
/// no `/fly` in `logic::commands` and deliberately so, since whether
/// players may fly is a decision about a particular server rather than
/// about the game. The client's embedded server has mods off (see
/// `primitive_server/Cargo.toml`), so a singleplayer world compiles
/// without this and cannot grant flight, which is the truth about it
/// rather than an oversight.
#[cfg(feature = "mods")]
pub(crate) fn set_flight(
    handle: &Arc<players::PlayerHandle>,
    flying: bool,
    speed: f32,
) -> bool {
    let speed = if speed.is_finite() && speed > 0.0 {
        speed.clamp(1.0, 80.0)
    } else {
        players::DEFAULT_FLY_SPEED
    };
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.flying == flying && (!flying || (state.fly_speed - speed).abs() < 0.01) {
            return false;
        }
        state.flying = flying;
        state.fly_speed = speed;
        state.anticheat.set_flying(flying);
        // Whatever height they were at is not a fall they took. Coming
        // *out* of flight starts a new one from here, which is the
        // honest answer -- switching it off over a canyon should hurt.
        state.vitals.clear_fall();
    }
    handle.send(ServerMessage::Flight { enabled: flying, speed });
    true
}

/// Server-authoritative reposition. Reuses `PositionCorrection`, which
/// the client already obeys unconditionally, so no new message type and
/// no new client code path is needed for teleports.
///
/// **`f64` in, as every position is kept** (`PROTOCOL_VERSION`'s
/// fifty-seven): a `/tp` to the far side of an Earth-sized planet is twenty
/// million blocks out, where an `f32` has a gap of two between its
/// neighbours, and the place a player was sent was the even column beside
/// the one asked for. Callers holding an `f32` still pass it.
///
/// **And taken into the world's range on a planet** (`primitive_shared::
/// wrap`), with the lap the anticheat already holds: a `/tp` past the date
/// line is a `/tp` to the place a lap back.
pub(crate) fn teleport(handle: &Arc<players::PlayerHandle>, x: impl Into<f64>, y: impl Into<f64>, z: impl Into<f64>, why: &str) {
    let (x, y, z) = (x.into(), y.into(), z.into());
    let x = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let x = state.anticheat.wrap().wrap(x, primitive_shared::wrap::Row::of(z));
        state.position = (x, y, z);
        // Tell the anti-cheat too, or the jump it just authorised looks
        // exactly like the teleport hack it exists to catch -- and fenced
        // (`AntiCheat::teleported_to`), or the transform already in the
        // socket from where the player was undoes it.
        state.anticheat.teleported_to((x, y, z));
        // And the fall tracker, or being moved downwards -- by `/tp`, by
        // a plugin, or by a rubber-band correction -- arrives as fall
        // damage for a fall that never happened.
        state.vitals.clear_fall();
        x
    };
    handle.send(ServerMessage::PositionCorrection { x, y, z, reason: why.to_string() });
}

/// Reads operator commands from the server's own stdin.
pub(crate) async fn console_loop(ctx: Arc<Context>) {
    // **Read on a thread of its own, not with `tokio::io::stdin`.** Tokio's
    // stdin is a blocking read on the runtime's blocking pool, a read in
    // flight cannot be cancelled, and the runtime waits for its blocking
    // pool when it shuts down: `stop` printed "bye" and the process stayed
    // up until somebody pressed Enter -- five times in six on a test night.
    // A detached thread is not waited for; the process ends under it.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<std::io::Result<String>>();
    std::thread::Builder::new()
        .name("console".into())
        .spawn(move || {
            use std::io::BufRead;
            for line in std::io::stdin().lock().lines() {
                if tx.send(line).is_err() {
                    return;
                }
            }
        })
        .ok();
    say!(ctx.admin.log, "[server] console ready -- type 'help' for commands");
    loop {
        let line = tokio::select! {
            line = rx.recv() => line.transpose(),
            _ = ctx.shutdown_requested() => break,
        };
        match line {
            Ok(Some(line)) => {
                if line.trim().is_empty() {
                    continue;
                }
                // Kept, not printed: the terminal already shows what was
                // typed, and the log a panel reads would otherwise hold the
                // answers to questions it never saw.
                ctx.admin.log.push(admin::Stream::Out, format!("[console] > {}", line.trim()));
                for reply in run_command(&ctx, &line, commands::Permission::Operator, None) {
                    say!(ctx.admin.log, "[console] {reply}");
                }
            }
            // stdin closed (running detached or piped from /dev/null):
            // that's normal, just stop reading. The server keeps serving.
            Ok(None) => break,
            Err(e) => {
                say!(err ctx.admin.log, "[console] read error: {e}");
                break;
            }
        }
    }
}

/// Whether somebody who connects waits at the door until something says
/// who they are. See `net::gate`, and `settings.require_verification` for
/// why a plugin answering `on_join_unverified` shuts it by itself.
pub(crate) fn door_is_shut(ctx: &Arc<Context>) -> bool {
    ctx.settings.require_verification || door_wants_a_plugin(ctx)
}

/// What the profiles say about this session's operator rights, counted
/// only for a session that proved its name (`PlayerHandle::proven`).
/// `None` for a handle with no profile behind it.
///
/// **One answer for the chat, the give menu, the rules and the native
/// mods**, because all four used to ask `Profiles::is_operator` on their
/// own, and the hole was the same in each: the profile is found by the
/// name a client typed, so an operator whose name had no password was an
/// operator for anybody who typed it at an open door. The record is not
/// touched -- the real owner, coming in by password or device key, has
/// their rights back on the same line -- it is only not believed for a
/// session that proved nothing. A world of one's own never gets here
/// (`RunOptions::local_operator` answers first, everywhere).
pub(crate) fn profile_says_operator(ctx: &Context, handle: &net::players::PlayerHandle) -> Option<bool> {
    let uuid = handle.uuid?;
    let operator = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner()).is_operator(uuid);
    Some(operator && handle.proven)
}

/// Every operator whose name has no password: what the startup warning
/// lists. See `profile_says_operator` for why it matters.
pub(crate) fn operators_without_passwords(ctx: &Context) -> Vec<String> {
    ctx.profiles
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .all()
        .into_iter()
        .filter(|p| p.operator && !ctx.credentials.has_password(&p.username))
        .map(|p| p.username.clone())
        .collect()
}

/// Whether a plugin is there to ask.
pub(crate) fn door_wants_a_plugin(ctx: &Arc<Context>) -> bool {
    ctx.plugins
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .handles("on_join_unverified")
}

#[cfg(test)]
mod extension_list_tests {
    use super::*;
    use primitive_shared::protocol::ExtensionKind;

    /// A build with no loaders says so, rather than answering an empty
    /// list.
    ///
    /// A screen handed an empty `items` and nothing else could only say
    /// "none installed", which is a different fact from "this build
    /// cannot run any" -- see `protocol::ExtensionList::native_api`.
    ///
    /// **The two halves of that answer stopped agreeing when
    /// singleplayer grew mods**, and this comment used to say they were
    /// one. A local world still carries no scripting engine -- the
    /// client embeds this crate with `default-features = false` and
    /// never links Rhai -- and it now *does* `dlopen`, because
    /// `primitive_client` asks for the `mods` feature back by name. So
    /// `scripts_supported` and `native_api` are read from their own
    /// features here rather than from one idea of "a client build".
    #[test]
    fn a_build_with_no_loaders_says_so_rather_than_answering_an_empty_list() {
        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        let list = extension_list(&ctx);
        assert!(list.items.is_empty(), "a fresh server has nothing loaded");
        assert_eq!(list.scripts_supported, cfg!(feature = "plugins"));
        assert_eq!(list.native_api.is_some(), cfg!(feature = "mods"));
    }

    /// The screen's answer and `/mods`' answer are built from the same
    /// host state and count the same things.
    ///
    /// They are two renderings of one fact, and the whole reason the
    /// second exists is that a screen must not parse a console's lines
    /// -- see `protocol::ExtensionList`. What has to hold is that the
    /// number the console prints in its header is the number of rows
    /// the screen would draw, whatever that number is.
    #[test]
    fn the_screen_and_the_console_count_the_same_extensions() {
        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        let list = extension_list(&ctx);
        let printed = run_command(&ctx, "/mods", commands::Permission::Operator, None);

        // "N plugin(s), M active:" -- the header the console prints.
        let counted = |suffix: &str| -> Option<usize> {
            printed
                .iter()
                .find(|line| line.contains(suffix))
                .and_then(|line| line.split_whitespace().next())
                .and_then(|n| n.parse::<usize>().ok())
        };
        let scripts = list
            .items
            .iter()
            .filter(|item| item.kind == ExtensionKind::Script)
            .count();
        assert_eq!(
            counted("plugin(s)"),
            Some(scripts),
            "the console and the screen disagree about the plugins: {printed:?}",
        );
        #[cfg(feature = "mods")]
        {
            let native = list
                .items
                .iter()
                .filter(|item| item.kind == ExtensionKind::Native)
                .count();
            assert_eq!(
                counted("mod(s)"),
                Some(native),
                "the console and the screen disagree about the mods: {printed:?}",
            );
        }
    }
}

/// A password being hashed holds up nobody else's hooks.
#[cfg(all(test, feature = "plugins"))]
#[path = "password_lock_tests.rs"]
mod password_lock_tests;
