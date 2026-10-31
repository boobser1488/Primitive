use super::*;
use primitive_shared::inventory::Inventory;
use primitive_shared::types::{BLOCK_STONE, BLOCK_WATER};

/// A directory that removes itself, so a failed run does not leave
/// half a world in the system temp folder. Deliberately not under
/// `saves/`: those are somebody's real worlds.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "primitive_save_cmd_{}_{tag}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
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

/// A server on an ordinary world, and the chest of the first ruin
/// with one, generated and in the cache.
fn ruin_chest_context(tag: &str) -> (TempDir, Arc<Context>, containers::ChestPos) {
    let dir = TempDir::new(tag);
    let settings = ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: dir.0.display().to_string(),
        plugin_dir: String::new(),
        ..Default::default()
    };
    let ctx = build_context(settings, RunOptions::embedded()).expect("context");
    let at = primitive_shared::worldgen::ruins_in(ctx.world.generator(), (-960, -960), (960, 960))
        .into_iter()
        .find_map(|ruin| ruin.chest)
        .expect("no ruin with a chest within a kilometre of spawn");
    let (pos, _, _) = primitive_shared::types::ChunkPos::from_global(at.0, at.2);
    ctx.world.insert(ctx.world.generate(pos));
    (dir, ctx, at)
}

#[test]
fn a_ruin_chest_is_filled_once_and_an_emptied_one_stays_empty() {
    let (_dir, ctx, at) = ruin_chest_context("ruin_once");
    assert!(ctx.chests.lock().unwrap().contents(at).is_empty(), "stocked before anybody came");
    unseal_ruin_chest(&ctx, at);
    assert!(!ctx.chests.lock().unwrap().contents(at).is_empty(), "opened a ruin chest and found nothing");
    assert!(ctx.world.is_edited(at.0, at.1, at.2), "the seal was not recorded in the world");

    // Taken out to the last stick -- and the next time it is opened
    // it is still empty, which is the bug a restocking chest would be.
    ctx.chests.lock().unwrap().take(at);
    unseal_ruin_chest(&ctx, at);
    assert!(ctx.chests.lock().unwrap().contents(at).is_empty(), "an emptied ruin chest filled itself again");
}

#[test]
fn breaking_a_ruin_chest_nobody_opened_spills_what_was_in_it() {
    let (_dir, ctx, at) = ruin_chest_context("ruin_spill");
    let before = ctx.items.lock().unwrap().len();
    spill_chest(&ctx, at);
    let after = ctx.items.lock().unwrap().len();
    assert!(after > before, "a sealed ruin chest broke open with nothing in it");
}

#[test]
fn a_chest_a_player_built_is_never_taken_for_a_ruins() {
    let (_dir, ctx, at) = ruin_chest_context("ruin_built");
    // The same cell, but built: the edit is there before any seal is.
    ctx.world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_CHEST);
    unseal_ruin_chest(&ctx, at);
    assert!(ctx.chests.lock().unwrap().contents(at).is_empty(), "a built chest came with a ruin's things in it");
}

/// A server with somewhere to save to, and something in every one of
/// the three places a save has to reach.
fn loaded_context(dir: &std::path::Path) -> Arc<Context> {
    let settings = ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: dir.display().to_string(),
        plugin_dir: String::new(),
        ..Default::default()
    };
    let ctx = build_context(settings, RunOptions::embedded()).expect("context");

    // A block edit, a chest with something in it, and a player who
    // has been here. One of each, because the bug was that only the
    // first of the three came out.
    ctx.world.set_block(0, 40, 0, BLOCK_STONE);
    {
        let mut chests = ctx.chests.lock().unwrap();
        chests.edit((0, 40, 1), |inventory| {
            inventory.add(BLOCK_WATER, 3);
        });
    }
    {
        let mut profiles = ctx.profiles.lock().unwrap();
        let joined = profiles.join("saver", (1.0, 2.0, 3.0), 20.0);
        profiles.store(
            joined.uuid,
            Inventory::new(),
            (9.0, 8.0, 7.0),
            0.0,
            0.0,
            20.0,
            20.0,
            0,
            crate::profiles::StoredBody::default(),
        );
    }
    ctx
}

#[test]
fn save_writes_the_chests_and_the_players_as_well_as_the_blocks() {
    // **The data-loss bug.** An operator types `/save` before doing
    // something risky, the server then dies, and the world comes
    // back with the walls they built and none of the things they
    // put behind them: chests and death packs open empty, and every
    // player is rolled back to the last autosave.
    let dir = TempDir::new("all_three");
    let ctx = loaded_context(&dir.0);

    let said = run_command(&ctx, "/save", commands::Permission::Operator, None);

    assert!(dir.0.join("edits.bin").exists(), "the blocks were not written");
    assert!(dir.0.join("chests.bin").exists(), "the chests were not written");
    assert!(
        dir.0.join("players.bin").exists(),
        "the player profiles were not written"
    );
    // ...and it said so, in all three. An operator who is told "the
    // world is saved" when two thirds of it are not is the whole of
    // how this bug went unnoticed.
    let reply = said.join(" ");
    for expected in ["1 block edit", "1 chest", "1 profile"] {
        assert!(reply.contains(expected), "'{expected}' missing from: {reply}");
    }
}

#[test]
fn a_save_taken_while_sand_is_falling_writes_the_sand_too() {
    // The seam, not the routine -- the same distinction the test
    // above was written for. `ground_all` is unit-tested in
    // `logic::falling`; what this covers is that the save path
    // actually calls it. Without that call, a player who quits a
    // singleplayer world while a dune is coming down loses every
    // block that happened to be in the air, and the hole they mined
    // it out of is saved perfectly.
    let dir = TempDir::new("mid_fall");
    let ctx = loaded_context(&dir.0);

    // A short tower of sand over a floor, in a chunk that is really
    // loaded: `set_block` only reaches a cached chunk.
    let pos = ChunkPos::from_global(0, 0).0;
    if ctx.world.cached(pos).is_none() {
        let chunk = ctx.world.generate(pos);
        ctx.world.insert(chunk);
    }
    for y in 20..=30 {
        ctx.world.set_block(0, y, 0, primitive_shared::types::BLOCK_AIR);
    }
    ctx.world.set_block(0, 20, 0, BLOCK_STONE);
    for y in 26..=28 {
        ctx.world.set_block(0, y, 0, primitive_shared::types::BLOCK_SAND);
    }
    {
        let mut sim = ctx.falling.lock().unwrap();
        sim.on_block_changed(0, 26, 0);
        // Enough passes to get it airborne and not enough for any
        // of it to have landed.
        for _ in 0..5 {
            sim.step(&*ctx.world, 1.0 / 20.0);
        }
        assert!(sim.entity_count() > 0, "the fixture has to be mid-fall");
    }

    run_command(&ctx, "/save", commands::Permission::Operator, None);

    assert_eq!(
        ctx.falling.lock().unwrap().entity_count(),
        0,
        "the save left blocks in the air, which is where they are lost"
    );
    let landed = (21..=30)
        .filter(|&y| {
            ctx.world.cached_block(0, y, 0) == Some(primitive_shared::types::BLOCK_SAND)
        })
        .count();
    assert_eq!(landed, 3, "{landed} of three blocks of sand survived the save");
}

#[test]
fn a_world_with_no_directory_says_so_rather_than_pretending() {
    let settings = ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: String::new(),
        plugin_dir: String::new(),
        ..Default::default()
    };
    let ctx = build_context(settings, RunOptions::embedded()).expect("context");
    let said = run_command(&ctx, "/save", commands::Permission::Operator, None);
    assert!(
        said.iter().any(|line| line.contains("persistence is disabled")),
        "{said:?}"
    );
}

/// A second server on the same directory: what a restart reads back.
fn reopened(dir: &std::path::Path) -> Arc<Context> {
    let settings = ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: dir.display().to_string(),
        plugin_dir: String::new(),
        ..Default::default()
    };
    build_context(settings, RunOptions::embedded()).expect("context")
}

#[test]
fn the_pots_in_a_pit_kiln_survive_a_save_and_a_restart() {
    // **`save_everything` writes every store beside the world but one.**
    // The autosave writes `pits.bin` (`autosave_loop`), and `/save` and
    // `shutdown` -- which both go through `save_everything` -- never call
    // `save_pits`. So a kiln loaded with pots, followed by quitting a
    // singleplayer world inside the autosave's two minutes, comes back as
    // the kiln's *block* (the world is saved) with nothing in it: the pots
    // are gone, and the pit fires empty.
    use primitive_shared::types::BLOCK_JUG_RAW;
    let dir = TempDir::new("pit_kiln");
    let at = (3, 41, 3);
    {
        let ctx = loaded_context(&dir.0);
        ctx.pits.lock().unwrap().stock_kiln(at, &[BLOCK_JUG_RAW, BLOCK_JUG_RAW]);
        assert_eq!(ctx.pits.lock().unwrap().pottery(at).len(), 2, "the fixture has to hold the pots");
        run_command(&ctx, "/save", commands::Permission::Operator, None);
    }

    let again = reopened(&dir.0);
    let pots = again.pits.lock().unwrap().pottery(at).to_vec();
    assert_eq!(pots, vec![BLOCK_JUG_RAW, BLOCK_JUG_RAW], "the kiln came back from /save with {pots:?} in it");
}

#[test]
fn water_poured_just_before_a_save_still_runs_after_the_restart() {
    // **The flow's queue is the only record of which water is moving, and
    // it is not saved.** `water::Water` learns a cell needs looking at from
    // `on_block_changed` and from nothing else; nothing wakes it for the
    // water a world comes back with. So a cell of water on a flat floor
    // that had not finished spreading when the server stopped -- a jug
    // poured, a dam broken, a quit in the middle of a flood -- comes back
    // as a standing block of water with air beside it, and stays one until
    // somebody edits a cell next to it.
    let dir = TempDir::new("water_restart");
    let top = primitive_shared::types::CHUNK_SIZE_Y as i32 - 8;
    let at = (4, top, 4);
    let pour = |ctx: &Arc<Context>| {
        let pos = ChunkPos::from_global(0, 0).0;
        if ctx.world.cached(pos).is_none() {
            ctx.world.insert(ctx.world.generate(pos));
        }
    };
    let settle = |ctx: &Arc<Context>| {
        for _ in 0..60 {
            ctx.mechanics.lock().unwrap().step(&*ctx.world, 0.2);
        }
        primitive_shared::fluid::depth(ctx.world.cached_block(at.0, at.1, at.2).unwrap())
    };
    let ctx = loaded_context(&dir.0);
    pour(&ctx);
    for x in 0..9 {
        for z in 0..9 {
            ctx.world.set_block(x, top - 1, z, BLOCK_STONE);
            ctx.world.set_block(x, top, z, primitive_shared::types::BLOCK_AIR);
        }
    }
    ctx.world.set_block(at.0, at.1, at.2, BLOCK_WATER);
    notify_mechanics(&ctx, at.0, at.1, at.2);
    let full = primitive_shared::fluid::depth(BLOCK_WATER);
    run_command(&ctx, "/save", commands::Permission::Operator, None);
    // The premise: left running, this server spreads it.
    assert!(settle(&ctx) < full, "the fixture's water does not spread even without a restart");

    let again = reopened(&dir.0);
    pour(&again);
    assert_eq!(
        primitive_shared::fluid::depth(again.world.cached_block(at.0, at.1, at.2).unwrap()),
        full,
        "the save did not hold the water as it was poured"
    );
    let after = settle(&again);
    assert!(after < full, "after the restart the poured water stood a full {after} eighths high beside dry floor");
}

#[test]
fn a_crash_after_the_bags_came_off_a_horse_does_not_hang_the_load_on_it_twice() {
    // **The autosave writes the packs and not the horses.** `autosave_loop`
    // writes the profiles, the chests, the fires, the pits, the racks and
    // the carcasses -- and never `herd.bin` or `rafts.bin`, which only a
    // clean stop writes (`save_everything`). So after a crash the saddlebags
    // are as the last clean stop left them while the packs are as the last
    // autosave did: bags unloaded into a pack come back *both* in the pack
    // and on the horse, and a load put into the bags comes back nowhere.
    use crate::logic::falling::tests::TestWorld;
    use primitive_shared::animals::Species;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_COPPER_ORE};
    let dir = TempDir::new("herd_crash");
    let settings = ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: dir.0.display().to_string(),
        plugin_dir: String::new(),
        autosave_interval_secs: 5.0,
        ..Default::default()
    };
    let ctx = build_context(settings, RunOptions::embedded()).expect("context");
    let stand = (0.5f32, 41.0f32, 0.5f32);
    let horse = {
        let mut animals = ctx.animals.lock().unwrap();
        let horse = animals.spawn(Species::Horse, stand).expect("a horse");
        animals.keep_for_test(
            horse,
            primitive_shared::husbandry::Keeping { trust: 1.0, tame: true, ..primitive_shared::husbandry::Keeping::wild() },
        );
        let gear = animals.gear_for_test(horse).expect("gear");
        gear.saddle = true;
        let mut bags = Inventory::new();
        bags.add(BLOCK_COPPER_ORE, 30);
        gear.bags = Some(bags);
        horse
    };
    let uuid = ctx.profiles.lock().unwrap().join("rider", stand, 20.0).uuid;
    // The last clean stop: the bags on the horse, the rider's pack empty.
    run_command(&ctx, "/save", commands::Permission::Operator, None);

    // The bags come off into the rider's pack...
    let load = ctx.animals.lock().unwrap().gear_for_test(horse).expect("gear").bags.take().expect("bags");
    ctx.profiles.lock().unwrap().store(uuid, load, (0.5, 41.0, 0.5), 0.0, 0.0, 20.0, 20.0, 0, crate::profiles::StoredBody::default());
    // ...one autosave runs, and the process dies before the next clean stop.
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
    runtime.block_on(async {
        let _ = tokio::time::timeout(Duration::from_secs(8), autosave_loop(Arc::clone(&ctx), dir.0.clone())).await;
    });
    drop(ctx);

    let again = reopened(&dir.0);
    let in_packs: u32 = again.profiles.lock().unwrap().all().iter().map(|p| p.inventory.count(BLOCK_COPPER_ORE)).sum();
    let world = TestWorld::default();
    for z in -4..=4 {
        for x in -4..=4 {
            world.put(x, 40, z, BLOCK_STONE);
            for y in 41..44 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    let mut herd = crate::logic::animals::Animals::new();
    herd.load_herd(&dir.0).expect("read");
    herd.step(&world, &[(1, stand)], 0.05, 0.5);
    let on_horses: u32 = herd
        .ids()
        .into_iter()
        .filter_map(|id| herd.gear(id))
        .filter_map(|gear| gear.bags.map(|bags| bags.count(BLOCK_COPPER_ORE)))
        .sum();
    assert_eq!(in_packs, 30, "the autosave did not keep the pack");
    assert_eq!(
        in_packs + on_horses,
        30,
        "thirty ore went into the world and {} came back from the crash: {in_packs} in the pack, {on_horses} on the horse",
        in_packs + on_horses
    );
}

/// **A world saved with a barter stall in it opens, with a chest where the
/// stall stood and every thing that was on its counter and in its till still
/// in it** -- and the stall's own file, `stalls.bin`, does not stop it
/// opening, whatever is in it. The stall is gone from the game; a world that
/// had one is not.
#[test]
fn an_old_world_with_a_barter_stall_opens_with_a_chest_holding_its_goods() {
    use primitive_shared::types::{
        block_facing, block_kind, Facing, BlockId, BLOCK_CHEST, BLOCK_FLINT, BLOCK_HIDE, ORIENTATION_SHIFT, RETIRED_STALL,
    };
    let dir = TempDir::new("old_stall");
    let settings = || ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: dir.0.display().to_string(),
        plugin_dir: String::new(),
        ..Default::default()
    };
    let at = (40, 120, -24);
    {
        // The world as a build with stalls left it: the stall's id in the
        // overlay, facing east, its counter (squares 0..10) and its till
        // (10..20) in the container store at its cell, and its owner's file
        // beside them -- here a file no build could read, which is the worst
        // a stall's file can be.
        let old = build_context(settings(), RunOptions::embedded()).expect("context");
        old.world.set_block(at.0, at.1, at.2, RETIRED_STALL | ((Facing::East as BlockId) << ORIENTATION_SHIFT));
        old.chests.lock().unwrap().edit(at, |store| {
            store.add_within(0..10, BLOCK_FLINT, 12);
            store.add_within(10..20, BLOCK_HIDE, 2);
        });
        crate::stores::save_stores(&old, &dir.0, crate::stores::Occasion::Command);
        std::fs::write(dir.0.join("stalls.bin"), b"an owner and three prices").expect("stalls.bin");
    }

    let new = build_context(settings(), RunOptions::embedded()).expect("a world with a stall in it would not open");
    let (pos, _, _) = primitive_shared::types::ChunkPos::from_global(at.0, at.2);
    new.world.insert(new.world.generate(pos));
    let block = new.world.cached_block(at.0, at.1, at.2).expect("the stall's chunk");
    assert_eq!(block_kind(block), BLOCK_CHEST, "the stall did not become a chest");
    assert_eq!(block_facing(block), Facing::East, "the chest was turned from the way the stall faced");
    let store = new.chests.lock().unwrap().contents(at);
    assert_eq!(store.count(BLOCK_FLINT), 12, "the counter's flint did not come through");
    assert_eq!(store.count(BLOCK_HIDE), 2, "the till's hide did not come through");
    // ...and the next save writes the chest, so the next start has nothing
    // to do.
    assert!(new.world.has_unsaved_changes(), "the stall would be turned into a chest every start");
}

/// **A save keeps the layers.** Every depth of fallen snow, the cover and a
/// peak's whole block, laid in a row and saved: the world that comes back
/// has each of them, an eighth for an eighth -- the depth is in the id
/// (`dig::snow_eighths`), and the id is what a chunk is saved as. A drift
/// that came back a different depth, or as a peak's snow, would be a winter
/// that changed while nobody was playing, and a whole block of fallen snow
/// read as a peak's would never thaw.
#[test]
fn a_save_keeps_every_layer_of_snow_an_eighth_for_an_eighth() {
    use primitive_shared::dig::snow_layer;
    use primitive_shared::types::{BLOCK_SNOW, BLOCK_SNOW_COVER};
    let dir = TempDir::new("snow_layers");
    let top = primitive_shared::types::CHUNK_SIZE_Y as i32 - 8;
    let row: Vec<_> = (1..=8).map(snow_layer).chain([BLOCK_SNOW_COVER, BLOCK_SNOW]).collect();
    {
        let ctx = loaded_context(&dir.0);
        let pos = ChunkPos::from_global(0, 0).0;
        if ctx.world.cached(pos).is_none() {
            ctx.world.insert(ctx.world.generate(pos));
        }
        for (x, &id) in row.iter().enumerate() {
            ctx.world.set_block(x as i32, top - 1, 3, BLOCK_STONE);
            ctx.world.set_block(x as i32, top, 3, id);
        }
        run_command(&ctx, "/save", commands::Permission::Operator, None);
    }
    let again = reopened(&dir.0);
    let pos = ChunkPos::from_global(0, 0).0;
    if again.world.cached(pos).is_none() {
        again.world.insert(again.world.generate(pos));
    }
    for (x, &id) in row.iter().enumerate() {
        let back = again.world.cached_block(x as i32, top, 3);
        assert_eq!(back, Some(id), "{:?} eighths came back from a save as {back:?}", primitive_shared::dig::fallen_snow(id));
    }
}
