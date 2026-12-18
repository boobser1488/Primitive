//! What is written to disk, and when: the autosave, the shutdown save, a
//! backup, and the save the console asks for.
//!
//! The stores themselves (`stores`) say what each side file holds; here is
//! when they are all written and in what order, and the things that have
//! to be settled before a save is honest -- the falling blocks grounded,
//! the clock written down, the profiles of everybody still connected.
//! A file saved at shutdown and forgotten by the autosave is a world that
//! rewinds when the process is killed, which is the bug this module is
//! laid out to make visible.

use crate::*;

pub(crate) async fn autosave_loop(ctx: Arc<Context>, dir: PathBuf) {
    let mut ticker = tokio::time::interval(Duration::from_secs_f32(
        ctx.settings.autosave_interval_secs.max(5.0),
    ));
    ticker.tick().await; // the first tick fires immediately; skip it
    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            _ = ctx.shutdown_requested() => break,
        }
        // **Every store, from the one list** (`stores::STORES`) -- the same
        // walk `/save` and a clean stop take, so there is no store the
        // autosave writes and they do not, or the other way about. That is
        // how the pits, the herd and the rafts were each lost to one of the
        // three in turn.
        //
        // On a blocking worker: writing files from an async task parks a
        // runtime thread that is also driving player sockets and the tick
        // loop -- which in singleplayer is the same process as the game, so
        // it shows up as the world stuttering every autosave.
        let saved = {
            let ctx = Arc::clone(&ctx);
            let dir = dir.clone();
            tokio::task::spawn_blocking(move || stores::save_stores(&ctx, &dir, stores::Occasion::Autosave)).await
        };
        let Ok(saved) = saved else {
            say!(err ctx.admin.log, "[world] autosave task failed");
            continue;
        };
        for (store, written) in &saved.0 {
            match (store.file, written) {
                ("edits.bin", Ok(Some(n))) => say!(ctx.admin.log, "[world] autosaved {n} block edit(s)"),
                (_, Ok(Some(n))) if ctx.options.logging && *n > 0 => say!(ctx.admin.log, "[world] saved {n} {}", store.records),
                _ => {}
            }
        }
    }
}

/// What each mod saved, in one file beside the world's.
///
/// **Opaque bytes, keyed by mod name.** The host has no idea what is in
/// them and no business having one: a mod knows what its own state is,
/// and a key/value store here would be the server inventing a schema for
/// data it cannot read. What the server owns is the filing.
///
/// Its own file on the same terms the chests and the racks have theirs:
/// a world saved before mods existed has none, which reads as "no mod
/// has saved anything", and nothing has to be migrated.
#[cfg(feature = "mods")]
pub(crate) const MOD_SAVE_VERSION: u32 = 1;

#[cfg(feature = "mods")]
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct ModSaveFile {
    pub(crate) version: u32,
    pub(crate) blobs: Vec<(String, Vec<u8>)>,
}

/// Reads `mods.bin` back.
///
/// A missing file is not an error, and neither is one this build cannot
/// read: a mod's blob is that mod's business, and refusing to start a
/// world because one of them wrote something odd would be the server
/// taking a hostage. The mod is told it has no saved state, which is a
/// case every mod already has to handle -- it is what a fresh world
/// looks like.
#[cfg(feature = "mods")]
pub(crate) fn load_mod_blobs(dir: &std::path::Path) -> std::io::Result<Vec<(String, Vec<u8>)>> {
    let path = dir.join("mods.bin");
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let version: u32 = match bincode::deserialize(&bytes) {
        Ok(v) => v,
        Err(_) => return Ok(Vec::new()),
    };
    if version != MOD_SAVE_VERSION {
        return Ok(Vec::new());
    }
    match bincode::deserialize::<ModSaveFile>(&bytes) {
        Ok(save) => Ok(save.blobs),
        Err(_) => Ok(Vec::new()),
    }
}

/// Where the world's own hour is kept.
///
/// **One number, written as text.** Everything else beside a world is a
/// binary file because everything else is thousands of records; this is
/// a single fraction of a day, and a fraction of a day is a thing an
/// operator wants to be able to read and change with an editor -- "the
/// server is stuck at night" is a support question, and `0.5` typed
/// into a file is the answer to it.
pub(crate) fn clock_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join("clock.txt")
}

pub(crate) fn load_time_of_day(dir: &std::path::Path) -> Option<f32> {
    let text = std::fs::read_to_string(clock_path(dir)).ok()?;
    let parsed: f32 = text.trim().parse().ok()?;
    (parsed.is_finite() && parsed >= 0.0).then_some(parsed)
}

/// Copies one connected player's state into their profile.
///
/// Called when they leave, and for everyone on every autosave.
pub(crate) fn store_profile(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let Some(uuid) = handle.uuid else {
        return;
    };
    let (inventory, position, yaw, pitch, health, nourishment, slot, body) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (
            state.inventory.clone(),
            state.position,
            state.yaw,
            state.pitch,
            state.vitals.health(),
            state.vitals.nourishment(),
            state.selected_slot as u8,
            profiles::StoredBody {
                equipment: state.equipment.clone(),
                hydration: state.vitals.hydration(),
                body_c: state.vitals.temperature(),
                wetness: state.vitals.wetness(),
                fatigue: state.vitals.fatigue(),
                injuries: *state.vitals.injuries(),
                // ...and the illness, which used to be cured by quitting
                // to the menu. See `profiles::Profile::sick_for`. With
                // what is still being digested folded in, so logging out
                // before it arrives does not escape it.
                sick_for: state.vitals.illness_owed(),
                // ...and the ground, if they are on it: leaving no longer
                // finishes a body that is down. See `Profile::downed`.
                downed: state.vitals.downed().map(|down| (down, state.vitals.downed_words().to_string())),
            },
        )
    };
    // What they have found and where their bags are, read under a second
    // short lock rather than as two more columns of the tuple above: that
    // tuple is the body, and this is the memory -- see
    // `Profiles::remember`.
    let (discovered, bags, trail) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.discovered.clone(), state.bags.clone(), state.trail.clone())
    };
    let mut profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
    profiles.remember(uuid, &discovered, &bags, &trail);
    profiles.store(
        uuid,
        inventory,
        position,
        yaw,
        pitch,
        health,
        nourishment,
        slot,
        body,
    );
}

/// Tell everyone why they're being disconnected, then persist the world.
/// Order matters: players first (so the message goes out while sockets are
/// still alive), save second (so it happens even if a client hangs).
pub(crate) async fn shutdown(ctx: &Arc<Context>, world_dir: Option<PathBuf>) {
    let online = ctx.registry.len();
    if online > 0 {
        if ctx.options.logging {
            say!(ctx.admin.log, "[server] disconnecting {online} player(s)");
        }
        ctx.registry
            .broadcast(ServerMessage::Kick(DisconnectReason::ServerShutdown));
        for handle in ctx.registry.handles() {
            handle.request_kick(DisconnectReason::ServerShutdown);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    // A tree still in the air lands before the world is saved.
    land_trees(ctx, u64::MAX);
    if let Some(dir) = world_dir {
        for line in save_everything(ctx, &dir, stores::Occasion::Stop) {
            if ctx.options.logging {
                say!(ctx.admin.log, "[world] {line}");
            }
        }
    }
    // The mods, told before anything is written: a mod's `on_unload` is
    // its last chance to hand the host a blob, and a save that ran first
    // would write the one from before.
    //
    // `stop_all` rather than `ServerStopping` through `notify_mods!` and
    // then `unload_all`: the connections and the tick loop are still
    // running at this point and still calling into the mods, and the
    // libraries must not be closed under them -- see `mods::Gate`.
    #[cfg(feature = "mods")]
    mods::stop_all(ctx);

    // The generator pool, joined rather than left to the allocator.
    //
    // It holds an `Arc<World>`, and the client starts and stops one of
    // these per singleplayer session: threads still running after the
    // player went back to the menu would keep the last world's terrain
    // alive underneath the next one's. Joined *after* the save, because
    // a chunk a worker is halfway through is a chunk the save has
    // already decided it does not contain.
    ctx.chunks.stop();
    // The Rust mods that asked to be told (`rustmod::StopFn`), last: after
    // the save, so a mod showing the server -- ServerGui+ -- shows it to the
    // end, and before `main` returns and takes any thread of theirs with it.
    for (_, on_stop) in &ctx.rust.stop {
        on_stop(ctx);
    }
    if ctx.options.logging {
        say!(ctx.admin.log, "[server] bye");
    }
}

/// Writes down everything a running server is holding in memory, and
/// says what it did.
///
/// **The three files are one operation, and the whole point of this
/// function is that there is nowhere left to write only some of them.**
/// A world is not `edits.bin`: it is the block overlay, the chests, and
/// the profiles that hold what every player is carrying and where they
/// are standing. Saving the overlay alone is worse than not saving at
/// all, because it produces a world whose *buildings* are current and
/// whose *contents* are as old as the last autosave -- so the chest a
/// player filled five minutes ago opens empty next to the wall they
/// built around it, and the pack they filled is gone with it.
///
/// That is exactly what `/save` used to do, while the help line promised
/// to "flush the world to disk". `shutdown` had all three calls in the
/// right order and `/save` had one of them, which is the shape a bug
/// like this always has: two callers that must agree, written twice.
/// Now there is one caller's worth of code and two callers.
///
/// Which files there are, and in what order they go, is not decided here
/// any more: it is `stores::STORES`, walked by the autosave as well, so the
/// three writes cannot drift apart again. A failure to write one store is
/// said in the answer and does not stop the rest -- half a save is bad, but
/// a save abandoned at the first error is worse.
pub(crate) fn save_everything(ctx: &Arc<Context>, dir: &std::path::Path, occasion: stores::Occasion) -> Vec<String> {
    let mut said = Vec::new();
    // **Before anything is written: put down whatever is in the air.**
    // A falling block is an entity in memory, the cell it left is
    // already an edit in the overlay, and the save format knows only
    // about cells -- so a world saved while a dune was coming down came
    // back with that sand missing from both ends. Finishing the fall
    // first costs a few dozen passes over a handful of entities and
    // puts every block exactly where it was going. See
    // `falling::FallingBlocks::ground_all` for the alternative that was
    // rejected (teaching the format about things in mid-air).
    let grounded = ground_the_falling(ctx);
    if !grounded.is_empty() {
        // Anyone still connected -- `/save` is not only a shutdown --
        // has to see the landing, or their copy of the world keeps a
        // hole where the sand used to be.
        broadcast_changes(ctx, grounded);
    }
    // Every store, from the one list, whatever failed: see `stores`.
    let saved = stores::save_stores(ctx, dir, occasion);
    said.extend(saved.failures());
    // One line naming every part of it, because the whole bug this format
    // is answering was an operator being told "the world is saved" when two
    // thirds of it were not.
    said.push(format!(
        "saved {} block edit(s), {} chest(s), {} fire(s), {} rack(s), {} carcass(es), {} kept animal(s), {} raft(s), {} profile(s) and the clock at {:.3} to {}",
        saved.count("edits.bin"),
        saved.count("chests.bin"),
        saved.count("fires.bin"),
        saved.count("racks.bin"),
        saved.count("carrion.bin"),
        saved.count("herd.bin"),
        saved.count("rafts.bin"),
        saved.count("players.bin"),
        ctx.clock.world_days(),
        dir.display()
    ));
    said
}

/// **`/backup`: a save and a copy, as one moment.** The world is put down
/// whole first, exactly as `/save` puts it (falling blocks grounded, every
/// store from `stores::STORES`), and copied while no other save can start
/// (`stores::backup`): what is copied is the save just made, never a world
/// with the autosave's next picture half written into it.
pub(crate) fn backup_everything(ctx: &Arc<Context>, dir: &std::path::Path, name: &str) -> Vec<String> {
    let grounded = ground_the_falling(ctx);
    if !grounded.is_empty() {
        broadcast_changes(ctx, grounded);
    }
    let into = admin::backup_root(dir).join(name);
    if into.exists() {
        return vec![format!("there is a backup called '{name}' already")];
    }
    let (saved, copied) = stores::backup(ctx, dir, &into, stores::Occasion::Command);
    let mut said = saved.failures();
    said.push(match copied {
        Ok(files) => format!("backed up {files} file(s) of {} into {}", dir.display(), into.display()),
        Err(e) => format!("the backup failed: {e}"),
    });
    said
}

/// Puts down whatever is in the air, so the save that follows has it where
/// it was going. See `save_everything`.
pub(crate) fn ground_the_falling(ctx: &Arc<Context>) -> Vec<BlockChange> {
    let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
    sim.ground_all(&*ctx.world)
}

/// What `/save` actually writes.
///
/// Driven through `run_command` rather than by calling `save_everything`
/// directly, because the bug this covers was not in any save routine: it
/// was in the *command*, which called one of the three and was
/// documented as flushing the world. A test of the routine would have
/// passed throughout.
#[cfg(test)]
#[path = "save_command_tests.rs"]
mod save_command_tests;

#[cfg(test)]
mod clock_tests {
    use super::*;

    /// A world remembers which hour it was left at.
    ///
    /// **It did not, and nothing else about a world was treated that
    /// way.** Blocks, chests, fires, racks and profiles were all
    /// written down; the clock alone started again from
    /// `start_time_of_day` every time the world was opened. So a player
    /// who logged out at dusk came back to mid-morning, a world had no
    /// history of its own days, and the menu had nothing to show the
    /// hour of -- which is what made the light jump the moment a world
    /// opened.
    #[test]
    fn a_world_reopens_at_the_hour_it_was_left_at() {
        let dir = std::env::temp_dir().join(format!(
            "primitive-clock-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("a place to save into");

        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        ctx.clock.set_time_of_day(0.83);
        stores::save_stores(&ctx, &dir, stores::Occasion::Command);

        assert!(
            load_time_of_day(&dir).is_some_and(|read| (read - 0.83).abs() < 1e-4),
            "the hour did not survive the file",
        );

        // ...and a world saved before any of this existed opens on the
        // hour a new world starts at, rather than refusing to open.
        // Every world there is until this ships is one of those.
        std::fs::remove_file(clock_path(&dir)).expect("remove the clock");
        assert_eq!(load_time_of_day(&dir), None, "a missing clock is not an hour");

        // A file somebody has edited into nonsense reads the same way.
        // A corrupted clock is not worth a save nobody can get into.
        std::fs::write(clock_path(&dir), "полдень\n").expect("write nonsense");
        assert_eq!(load_time_of_day(&dir), None, "nonsense was read as an hour");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_autosave_writes_down_the_day_and_the_carcasses_so_a_crash_does_not_rewind_them() {
        use primitive_shared::animals::{carcass_at_stage, Species};
        let dir = std::env::temp_dir().join(format!(
            "primitive-autosave-calendar-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));

        let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
        ctx.clock.set_time_of_day(0.61);
        {
            let mut carrion = ctx.carrion.lock().unwrap();
            carrion.on_block_changed(4, 30, 4);
            carrion.reconcile(8, |_| Some(carcass_at_stage(Species::Deer, 0)));
        }

        // Into a directory that does not exist yet, which is what a world
        // nobody has edited looks like at its first autosave.
        let saved = stores::save_stores(&ctx, &dir, stores::Occasion::Autosave);
        let day = ctx.clock.world_days();
        assert_eq!(saved.count("carrion.bin"), 1, "the autosave did not write the carcass down");
        assert!(
            load_time_of_day(&dir).is_some_and(|read| (read - day).abs() < 1e-3),
            "the autosave did not write the day down"
        );
        assert!((day.rem_euclid(1.0) - 0.61).abs() < 1e-3, "it wrote the wrong hour: {day}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
