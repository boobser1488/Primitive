use super::*;
use crate::{build_context, RunOptions, ServerSettings};

/// A directory that removes itself, so a failed run does not leave half a
/// world in the system temp folder.
struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("primitive_stores_{}_{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn server_on(dir: &Path) -> Arc<Context> {
    let settings = ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: dir.display().to_string(),
        plugin_dir: String::new(),
        autosave_interval_secs: 5.0,
        ..Default::default()
    };
    build_context(settings, RunOptions::embedded()).expect("context")
}

fn every_file() -> Vec<&'static str> {
    STORES.iter().map(|store| store.file).collect()
}

/// **Every store is written by the autosave, by `/save` and by a clean
/// stop -- all of them, in the one order.** The three each kept a list once,
/// and each list was missing something a player then lost: the pits from
/// `/save` and the stop, the herd and the rafts from the autosave, the peat,
/// the walls and the caches from everything but the racks' own function.
/// Driven through the three real doors -- the loop, the command, the stop --
/// and not through `save_stores`, which would pass whichever of them forgot
/// to call it.
#[test]
fn every_store_is_written_by_the_autosave_by_save_and_by_a_clean_stop() {
    // The autosave, one round of it: the shortest interval it takes is five
    // seconds, and the crate's tokio has no paused clock to skip them with.
    let autosaved = TempDir::new("autosave");
    let ctx = server_on(&autosaved.0);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
    runtime.block_on(async {
        let saving = tokio::spawn(crate::autosave_loop(Arc::clone(&ctx), autosaved.0.clone()));
        for _ in 0..300 {
            if walked::files(&autosaved.0, Occasion::Autosave).len() >= STORES.len() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        ctx.request_shutdown();
        let _ = saving.await;
    });
    let autosave = walked::files(&autosaved.0, Occasion::Autosave);
    assert_eq!(&autosave[..STORES.len().min(autosave.len())], &every_file()[..], "the autosave wrote a different list");

    // `/save`, typed.
    let commanded = TempDir::new("command");
    let ctx = server_on(&commanded.0);
    crate::run_command(&ctx, "/save", crate::commands::Permission::Operator, None);
    assert_eq!(walked::files(&commanded.0, Occasion::Command), every_file(), "/save wrote a different list");

    // A clean stop.
    let stopped = TempDir::new("stop");
    let ctx = server_on(&stopped.0);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
    runtime.block_on(crate::shutdown(&ctx, Some(stopped.0.clone())));
    assert_eq!(walked::files(&stopped.0, Occasion::Stop), every_file(), "a clean stop wrote a different list");

    // ...and each of those files is on the disk after a write that had
    // something to say: the ones that write every time are there whatever.
    for always in ["edits.bin", "haunts.bin", "clock.txt"] {
        assert!(stopped.0.join(always).exists(), "{always} is not on the disk after a stop");
    }
}

/// **Two walks over the stores never write side by side.** The autosave is
/// not waited for, so a stop or a `/save` that came while it was writing
/// walked the list beside it: two writers of each `.tmp`, the second
/// truncating it under the first -- a store that could come back unreadable,
/// and an unreadable store is read as an empty one. Started together, over
/// and over, every file of one walk is written before any of the other.
#[test]
fn an_autosave_and_a_save_started_together_write_one_after_the_other() {
    let dir = TempDir::new("together");
    let ctx = server_on(&dir.0);
    for _ in 0..8 {
        let start = Arc::new(std::sync::Barrier::new(2));
        let walks: Vec<_> = [Occasion::Autosave, Occasion::Command]
            .into_iter()
            .map(|occasion| {
                let (ctx, dir, start) = (Arc::clone(&ctx), dir.0.clone(), Arc::clone(&start));
                std::thread::spawn(move || {
                    start.wait();
                    save_stores(&ctx, &dir, occasion);
                })
            })
            .collect();
        for walk in walks {
            walk.join().expect("a walk panicked");
        }
    }
    let order = walked::occasions(&dir.0);
    assert_eq!(order.len(), 16 * STORES.len(), "the walks wrote {} files", order.len());
    for (n, walk) in order.chunks(STORES.len()).enumerate() {
        assert!(walk.iter().all(|o| *o == walk[0]), "walk {n} wrote beside another: {walk:?}");
    }
}

/// **A store is written by the list, and only by the list.** One that wrote
/// a second file as a favour -- the racks writing the peat, the walls and
/// the caches; the thirst writing what is growing -- was a store whoever
/// kept a list did not know they had. So: one file a store, and no two
/// stores claim one file.
#[test]
fn every_store_writes_one_file_and_no_two_write_the_same() {
    let mut files = every_file();
    files.sort_unstable();
    let before = files.len();
    files.dedup();
    assert_eq!(files.len(), before, "two stores write one file");
}

/// What the server keeps in a store field: written to `file` by `STORES`.
fn stored<T: ?Sized>(_: &T, file: &'static str) -> (&'static str, Option<&'static str>) {
    (file, Some(file))
}

/// ...or not written by the list, and why -- the reason is the point: it is
/// what the next person to add a field has to be able to say.
fn not_saved<T: ?Sized>(_: &T, why: &'static str) -> (&'static str, Option<&'static str>) {
    assert!(!why.is_empty());
    (why, None)
}

/// **A new store cannot be added to the server without being put in the
/// list, or written down here as not saved with the reason.** Every field of
/// the server's `Context` is named below, without `..`: a field added to it
/// is a compile error in this test until somebody says which it is, and one
/// said to be stored is checked against `STORES`. This is what stops the
/// next store being written by the autosave alone, or by nothing.
#[test]
fn every_field_of_the_server_is_in_the_list_of_stores_or_says_why_it_is_not() {
    let dir = TempDir::new("fields");
    let ctx = server_on(&dir.0);
    let Context {
        settings,
        options,
        world,
        snow_held,
        falling,
        tree_falls,
        mechanics,
        spills,
        items,
        fires,
        pits,
        wildfire,
        upheaval,
        shelters,
        growth,
        carrion,
        vermin,
        fishing,
        animals,
        rafts,
        arrows,
        tracks,
        sky,
        storm,
        chests,
        handwork_gate,
        drying,
        peat,
        walls,
        caches,
        smelting,
        mortars,
        spits,
        #[cfg(feature = "mods")]
        mods,
        rust,
        plugins,
        rules,
        profiles,
        credentials,
        gate,
        password_jobs,
        server_key,
        server_password,
        chunks,
        registry,
        clock,
        metrics,
        admin,
        world_dir,
        shutdown,
        started,
        paused,
        still,
        stall,
        late_wake_us,
        pacer,
    } = &*ctx;
    let ledger = vec![
        not_saved(settings, "the operator's settings file, which the server reads and never writes"),
        not_saved(options, "how this process was started"),
        stored(world, "edits.bin"),
        not_saved(falling, "grounded before every /save and stop (`ground_all`), so a block in the air lands in edits.bin"),
        not_saved(snow_held, "a photograph's hook (`PRIMITIVE_SNOW_LAYERS`), read from the environment each start; the snow it lays is in the chunks"),
        not_saved(tree_falls, "landed before a stop (`land_trees`); a tree in the air is seconds of a fall"),
        not_saved(mechanics, "what the world is about to do, worked out again from the blocks"),
        not_saved(spills, "water on its way, worked out again from the blocks"),
        stored(items, "items.bin"),
        stored(fires, "fires.bin"),
        stored(pits, "pits.bin"),
        stored(wildfire, "wildfire.bin"),
        stored(upheaval, "upheaval.txt"),
        not_saved(shelters, "a cache of rooms, surveyed again from the blocks"),
        stored(growth, "parched.txt"),
        stored(growth, "ripening.txt"),
        stored(carrion, "carrion.bin"),
        stored(vermin, "haunts.bin"),
        stored(fishing, "traps.bin"),
        stored(animals, "herd.bin"),
        stored(rafts, "rafts.bin"),
        // The ones in flight are a second or two and are not written; the
        // ones stuck in a block are (`Arrows::save`).
        stored(arrows, "arrows.bin"),
        not_saved(tracks, "prints fade; a restart is a rain"),
        not_saved(sky, "the weather, rolled again from the clock"),
        not_saved(storm, "a bolt is an instant"),
        stored(chests, "chests.bin"),
        not_saved(handwork_gate, "serialises opening and settling a hide; the skin itself is in chests.bin"),
        stored(drying, "racks.bin"),
        stored(peat, "peat.bin"),
        stored(walls, "walls.bin"),
        stored(caches, "caches.bin"),
        not_saved(smelting, "how far a burning hearth is: see `logic::smelting`"),
        not_saved(mortars, "the strokes a bowl has had: at most half a minute of pounding, and the handfuls are in the block (`logic::mortars`)"),
        not_saved(spits, "how far each side of a roast is: a few minutes over a fire, and the piece is in the block (`logic::spits`)"),
        #[cfg(feature = "mods")]
        stored(mods, "mods.bin"),
        not_saved(rust, "the Rust mods' chains: function pointers, built again from the libraries at every start"),
        not_saved(plugins, "scripts, read from their own folder"),
        not_saved(rules, "the owner's rules are code"),
        stored(profiles, "players.bin"),
        not_saved(credentials, "written the moment a password or a key changes (`credentials.toml`), never left for a save"),
        not_saved(gate, "who is at the door this minute"),
        not_saved(password_jobs, "password errands this minute; a crash loses the answer, never a password"),
        not_saved(server_key, "made once, the first time the world opens, and kept beside it from then on"),
        not_saved(server_password, "a setting"),
        not_saved(chunks, "the generator's workers"),
        not_saved(registry, "who is connected: what they carry is written through `players.bin`"),
        stored(clock, "clock.txt"),
        not_saved(metrics, "counters for the stats line"),
        not_saved(admin, "the log kept for a panel, a queue of console lines and a ping's clock; the bans are the operator's file beside the settings, written on every change"),
        not_saved(world_dir, "where the files go"),
        not_saved(shutdown, "a signal"),
        not_saved(started, "when this process began"),
        not_saved(paused, "this process's pause"),
        not_saved(still, "the pause a save takes its picture in"),
        not_saved(stall, "a test's door"),
        not_saved(late_wake_us, "a test's door"),
        not_saved(pacer, "the tick's clock"),
    ];
    let claimed: Vec<&str> = ledger.iter().filter_map(|&(_, file)| file).collect();
    for file in &claimed {
        assert!(every_file().contains(file), "{file} is said to be stored and is not in `STORES`");
    }
    for file in every_file() {
        assert!(claimed.contains(&file), "`STORES` writes {file} and no field of the server says it is its store");
    }
}

/// A connected player in `ctx`, with a profile, as `store_profile` finds one
/// when a save copies every pack into `players.bin`.
fn a_connected_player(ctx: &Arc<Context>, name: &str) -> Arc<crate::net::players::PlayerHandle> {
    let spawn = (0.5, 61.0, 0.5);
    let uuid = ctx.profiles.lock().unwrap().join(name, (0.5, 61.0, 0.5), 20.0).uuid;
    let (tx, rx) = tokio::sync::mpsc::channel(1024);
    std::mem::forget(rx);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget(chunk_rx);
    let mut handle = crate::net::players::PlayerHandle::new(
        ctx.registry.allocate_id(),
        name.to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        spawn,
        crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, spawn),
    );
    handle.uuid = Some(uuid);
    let handle = Arc::new(handle);
    assert!(ctx.registry.insert_unique(Arc::clone(&handle)));
    handle
}

/// Every regular file in `from`, copied into `to`: what is on the disk at
/// one instant, as a crash would leave it.
fn photograph(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("snapshot dir");
    for entry in std::fs::read_dir(from).expect("world dir").flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = std::fs::copy(entry.path(), to.join(entry.file_name()));
        }
    }
}

/// **A crash at any instant of an autosave brings back no more than there
/// was.** The autosave wrote `players.bin` first and the chests later, while
/// the game went on: a stack moved from a pack into a chest between the two
/// files was in both of them, and a process that died before the next save
/// came back with it twice -- on a server where anybody can make the process
/// die, a way to copy anything.
///
/// Played as it happens: one thread moves a stack between a connected
/// player's pack and a chest as fast as it can, the way `chest_move` does,
/// while saves run beside it; at every step of every save the world's folder
/// is photographed as a crash would leave it; and every photograph is opened
/// the way a server opens a world and counted.
#[test]
fn a_crash_at_any_instant_of_an_autosave_never_brings_back_more_than_there_was() {
    use primitive_shared::types::BLOCK_FLINT;
    const STACK: u32 = 40;
    let dir = TempDir::new("cut");
    let ctx = server_on(&dir.0);
    let at = (3, 60, 3);
    let player = a_connected_player(&ctx, "mover");
    player.state.lock().unwrap().inventory.add(BLOCK_FLINT, STACK);
    save_stores(&ctx, &dir.0, Occasion::Command);

    let photographs = TempDir::new("cut_photographs");
    let taken = Arc::new(std::sync::Mutex::new(Vec::new()));
    {
        let (taken, into) = (Arc::clone(&taken), photographs.0.clone());
        crash_points::watch(&dir.0, move |world: &Path| {
            let mut taken = taken.lock().unwrap();
            let to = into.join(format!("{}", taken.len()));
            photograph(world, &to);
            taken.push(to);
        });
    }
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut into_the_chest = true;
            while !done.load(std::sync::atomic::Ordering::Acquire) {
                // One message's worth, as `read_loop` runs one.
                let _one_message = ctx.still.enter();
                let mut state = player.state.lock().unwrap();
                let mut chests = ctx.chests.lock().unwrap();
                chests.edit(at, |chest| {
                    let (from, to) = if into_the_chest { (&mut state.inventory, chest) } else { (chest, &mut state.inventory) };
                    let moved = from.count(BLOCK_FLINT);
                    assert!(from.take_exact(BLOCK_FLINT, moved));
                    assert_eq!(to.add(BLOCK_FLINT, moved), 0);
                });
                into_the_chest = !into_the_chest;
            }
        });
        for _ in 0..6 {
            save_stores(&ctx, &dir.0, Occasion::Autosave);
        }
        done.store(true, std::sync::atomic::Ordering::Release);
    });
    crash_points::forget(&dir.0);

    let taken = taken.lock().unwrap().clone();
    assert!(taken.len() >= 6 * 3, "only {} instants were photographed", taken.len());
    let mut more = Vec::new();
    for (n, world) in taken.iter().enumerate() {
        recover(world);
        let mut profiles = crate::logic::profiles::Profiles::new();
        profiles.load(world).expect("players.bin");
        let mut chests = crate::logic::containers::Chests::new();
        chests.load(world).expect("chests.bin");
        let in_packs: u32 = profiles.all().iter().map(|p| p.inventory.count(BLOCK_FLINT)).sum();
        let in_chest = chests.contents(at).count(BLOCK_FLINT);
        if in_packs + in_chest > STACK {
            more.push((n, in_packs, in_chest));
        }
    }
    assert!(
        more.is_empty(),
        "{} of {} crashes came back with more flint than there was (instant, pack, chest): {more:?}",
        more.len(),
        taken.len()
    );
}

/// **How long a save holds the game still on a crowded world**, printed:
/// sixty players with full packs, two thousand filled chests, two thousand
/// things on the ground and two hundred thousand block edits. Not a pass or
/// a fail -- a machine's speed is not a property of the code -- but the
/// number the still moment (`Still`) costs, to be read before and after a
/// change to what a save pictures. `cargo test -p primitive_server --lib
/// the_pause_a_save -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, printed"]
fn the_pause_a_save_takes_on_a_crowded_world_is_printed() {
    use primitive_shared::types::{BLOCK_FLINT, BLOCK_PLANKS, BLOCK_STONE};
    let dir = TempDir::new("pause");
    let ctx = server_on(&dir.0);
    for n in 0..60 {
        let player = a_connected_player(&ctx, &format!("crowd{n}"));
        let mut state = player.state.lock().unwrap();
        for block in 1..=36u16 {
            state.inventory.add(block, 1);
        }
    }
    {
        let mut chests = ctx.chests.lock().unwrap();
        for n in 0..2000 {
            chests.edit((n % 100, 60, n / 100), |chest| {
                chest.add(BLOCK_FLINT, 64);
                chest.add(BLOCK_PLANKS, 64);
            });
        }
    }
    {
        let mut items = ctx.items.lock().unwrap();
        for n in 0..2000 {
            items.spawn(BLOCK_STONE, 1, (f64::from(n % 50), 70.0, f64::from(n / 50)), (0.0, 0.0, 0.0), None, std::time::Instant::now());
        }
    }
    for x in 0..500 {
        for z in 0..400 {
            ctx.world.set_block(x, 30, z, BLOCK_PLANKS);
        }
    }
    let mut pauses = Vec::new();
    for _ in 0..5 {
        let whole = std::time::Instant::now();
        save_stores(&ctx, &dir.0, Occasion::Command);
        let pause = ctx.metrics.save_pause_us.load(std::sync::atomic::Ordering::Relaxed);
        pauses.push((pause, whole.elapsed().as_micros()));
    }
    println!("[save pause] (held still us, whole save us) x5: {pauses:?}");
}
