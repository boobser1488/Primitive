use super::*;
use primitive_shared::cache::{BLOCK_CACHE_BUNDLE, BLOCK_CACHE_POT};
use primitive_shared::types::{BLOCK_AIR, BLOCK_COPPER_INGOT, BLOCK_DIRT, BLOCK_GRASS, BLOCK_RAW_MEAT, BLOCK_STONE};
use std::sync::Arc;

const AT: CachePos = (4, primitive_shared::showcase::GROUND_Y, 6);

/// One sniff, due now: the interval is the tick's business, the noses
/// are what is being tested.
fn sniff_now(caches: &mut Caches, world: &World, diggers: &[(Species, (f32, f32, f32))], rng: &mut Rng) -> Vec<DugUp> {
    caches.since_sniff = SNIFF_EVERY_SECONDS;
    caches.sniff(0.0, world, diggers, rng)
}

fn a_world_with_dirt_at(at: CachePos, block: BlockId) -> Arc<World> {
    let world = Arc::new(World::with_preset(7, primitive_shared::worldgen::Preset::Test, 64));
    let pos = primitive_shared::types::ChunkPos::from_global(at.0, at.2).0;
    world.insert(world.generate(pos));
    world.set_block(at.0, at.1, at.2, block);
    world
}

/// A holder with these stacks in its first squares.
fn holding(holder: BlockId, stacks: &[Stack]) -> Buried {
    let mut contents = Inventory::chest();
    for (slot, stack) in stacks.iter().enumerate() {
        contents.put_in_slot(slot, *stack);
    }
    Buried { holder, contents }
}

#[test]
fn a_cache_survives_the_grass_growing_over_it_and_comes_up_when_the_ground_goes() {
    let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
    let mut caches = Caches::new();
    let pot = holding(BLOCK_CACHE_POT, &[Stack::new(BLOCK_COPPER_INGOT, 12)]);
    caches.bury(AT, pot.clone());
    assert_eq!(caches.exposed(&world), 0, "a cache under plain dirt was let out");
    world.set_block(AT.0, AT.1, AT.2, BLOCK_GRASS);
    assert_eq!(caches.exposed(&world), 0, "the turf greening over a cache let it out");
    world.set_block(AT.0, AT.1, AT.2, BLOCK_AIR);
    assert_eq!(caches.exposed(&world), 1);
    assert!(caches.at(AT).is_none(), "an exposed cache is still listed as buried");
    assert_eq!(caches.take_opening(), vec![(AT, pot)], "the exposed cache did not come up whole");
}

#[test]
fn a_cache_survives_a_save_and_a_restart_and_so_does_one_on_its_way_up() {
    let dir = std::env::temp_dir().join(format!("primitive-caches-{}-{:?}", std::process::id(), std::thread::current().id()));
    let mut caches = Caches::new();
    let jug = primitive_shared::inventory::filled_jug(primitive_shared::types::BLOCK_GRAIN, 9);
    let pot = holding(BLOCK_CACHE_POT, &[jug, Stack::new(BLOCK_COPPER_INGOT, 5)]);
    caches.bury(AT, pot.clone());
    let bundle = holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_COPPER_INGOT, 3)]);
    caches.bury((1, 2, 3), bundle.clone());
    // Dug, and the server stops before the tick that stands it up.
    assert!(caches.unearth((1, 2, 3)));
    caches.save(&dir).unwrap();
    let mut back = Caches::new();
    assert_eq!(back.load(&dir).unwrap(), 2);
    assert_eq!(back.at(AT), Some(&pot), "the pot and the grain in its jug did not survive the restart");
    assert_eq!(back.at((1, 2, 3)), Some(&bundle), "a cache dug in the last tick before a crash was lost");
    assert!(!back.is_dirty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_one_stack_cache_from_the_first_format_comes_back_as_a_bundle_holding_it() {
    let dir = std::env::temp_dir().join(format!("primitive-caches-v1-{}-{:?}", std::process::id(), std::thread::current().id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The first build's file exactly: a version and a list of stacks.
    #[derive(Serialize)]
    struct V1 {
        version: u32,
        caches: Vec<(CachePos, Stack)>,
    }
    let bytes = bincode::serialize(&V1 { version: 1, caches: vec![(AT, Stack::new(BLOCK_COPPER_INGOT, 12))] }).unwrap();
    std::fs::write(dir.join("caches.bin"), bytes).unwrap();
    let mut caches = Caches::new();
    assert_eq!(caches.load(&dir).unwrap(), 1, "an old cache file did not open");
    let back = caches.at(AT).expect("the old cache was lost");
    assert_eq!(back.holder, BLOCK_CACHE_BUNDLE);
    assert_eq!(back.contents.slots()[0], Some(Stack::new(BLOCK_COPPER_INGOT, 12)), "the stack did not land in the first square");
    assert_eq!(back.contents.total_items(), 12, "the old cache gained or lost something");
    assert!(caches.is_dirty(), "an old file read is not written back in the new shape");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_boar_tears_open_a_bundle_of_meat_under_earth_and_never_a_pot_ingots_or_meat_under_stone() {
    let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
    let beside = (AT.0 as f32 + 2.0, AT.1 as f32 + 1.0, AT.2 as f32);
    let mut rng = Rng::seeded(5);
    let mut caches = Caches::new();
    let never = |caches: &mut Caches, rng: &mut Rng, species: Species, what: &str| {
        for _ in 0..200 {
            assert!(sniff_now(caches, &world, &[(species, beside)], rng).is_empty(), "{what}");
        }
    };
    caches.bury(AT, holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_COPPER_INGOT, 3)]));
    never(&mut caches, &mut rng, Species::Boar, "a boar dug up a bundle of ingots");
    caches.bury(AT, holding(BLOCK_CACHE_POT, &[Stack::new(BLOCK_RAW_MEAT, 3)]));
    never(&mut caches, &mut rng, Species::Boar, "a boar smelt meat through a pot's lid");
    world.set_block(AT.0, AT.1, AT.2, BLOCK_STONE);
    caches.bury(AT, holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_RAW_MEAT, 3)]));
    never(&mut caches, &mut rng, Species::Boar, "a boar dug through stone");
    world.set_block(AT.0, AT.1, AT.2, BLOCK_DIRT);
    never(&mut caches, &mut rng, Species::Deer, "a deer dug a cache");
    // ...and a boar does, within a handful of sniffs, and leaves the
    // ingots that were under the meat.
    caches.bury(AT, holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_RAW_MEAT, 3), Stack::new(BLOCK_COPPER_INGOT, 2)]));
    let dug = (0..60)
        .flat_map(|_| sniff_now(&mut caches, &world, &[(Species::Boar, beside)], &mut rng))
        .next()
        .expect("a boar beside a bundle of meat under earth never dug it");
    assert_eq!(dug.at, AT);
    assert_eq!(dug.fill, BLOCK_DIRT);
    assert_eq!(dug.eaten, vec![Stack::new(BLOCK_RAW_MEAT, 3)]);
    assert_eq!(dug.left.contents.count(BLOCK_COPPER_INGOT), 2, "the boar took the ingots with the meat");
    assert_eq!(dug.left.holder, BLOCK_CACHE_BUNDLE);
    assert!(caches.at(AT).is_none());
}

#[test]
fn nothing_far_off_smells_a_cache() {
    let world = a_world_with_dirt_at(AT, BLOCK_DIRT);
    let far = (AT.0 as f32 + SMELL_REACH + 3.0, AT.1 as f32, AT.2 as f32);
    let mut rng = Rng::seeded(9);
    let mut caches = Caches::new();
    caches.bury(AT, holding(BLOCK_CACHE_BUNDLE, &[Stack::new(BLOCK_RAW_MEAT, 3)]));
    for _ in 0..300 {
        assert!(sniff_now(&mut caches, &world, &[(Species::Bear, far)], &mut rng).is_empty());
    }
}

// ---- through the server: a player's gestures, a real world, a save ----

use crate::butchering_tests::{a_hunter, hold, FLOOR};
use primitive_shared::types::BLOCK_SAND;

/// A hole a stride from where the hunter stands: stone under it and on
/// all four sides, air in it.
const HOLE: CachePos = (1, FLOOR + 1, 1);

fn a_hole(ctx: &std::sync::Arc<crate::Context>) {
    for (dx, dy, dz) in [(0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
        assert!(ctx.world.set_block(HOLE.0 + dx, HOLE.1 + dy, HOLE.2 + dz, BLOCK_STONE));
    }
    assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, BLOCK_AIR));
    assert!(cache::is_hole(|x, y, z| ctx.world.cached_block(x, y, z), HOLE));
}

/// Stands `holder` in the hole with `stacks` in it, and puts `fill`
/// over it by the burying gesture.
fn bury(
    ctx: &std::sync::Arc<crate::Context>,
    handle: &std::sync::Arc<crate::net::players::PlayerHandle>,
    holder: BlockId,
    stacks: &[Stack],
    fill: BlockId,
) {
    assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, holder));
    ctx.chests.lock().unwrap().edit(HOLE, |store| {
        for (slot, stack) in stacks.iter().enumerate() {
            store.put_in_slot(slot, *stack);
        }
    });
    hold(handle, Some(Stack::new(fill, 4)));
    assert!(buries_here(ctx, HOLE, fill), "earth over a bundle in a hole is not a burial");
    bury_from_hand(ctx, handle, HOLE, fill);
}

#[test]
fn earth_over_a_pot_in_a_hole_leaves_nothing_but_earth_and_nothing_a_client_can_read() {
    let (ctx, handle, _rx) = a_hunter();
    a_hole(&ctx);
    let stacks = [Stack::new(BLOCK_COPPER_INGOT, 12), Stack::new(BLOCK_RAW_MEAT, 4)];
    bury(&ctx, &handle, BLOCK_CACHE_POT, &stacks, BLOCK_DIRT);
    assert_eq!(ctx.world.cached_block(HOLE.0, HOLE.1, HOLE.2), Some(BLOCK_DIRT), "the hole is not plain earth");
    // **Nothing any client is sent about this cell knows it is a cache**:
    // no container behind it, nothing in the store every container screen
    // and every rot broadcast reads, nothing a set-down message names.
    assert!(crate::set_down_item_message(&ctx, HOLE).is_none());
    assert!(ctx.chests.lock().unwrap().contents(HOLE).is_empty(), "the pot's contents stayed where a chest screen could read them");
    assert!(!primitive_shared::types::is_container(BLOCK_DIRT));
    let buried = ctx.caches.lock().unwrap().at(HOLE).cloned().expect("nothing was buried");
    assert_eq!(buried.holder, BLOCK_CACHE_POT);
    assert_eq!(buried.contents.count(BLOCK_COPPER_INGOT), 12);
    assert_eq!(buried.contents.count(BLOCK_RAW_MEAT), 4);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_DIRT), 3, "the earth was not spent");
}

#[test]
fn digging_the_cell_out_stands_the_bundle_back_in_its_hole_with_everything_in_it() {
    let (ctx, handle, _rx) = a_hunter();
    a_hole(&ctx);
    let stacks = [Stack::new(BLOCK_COPPER_INGOT, 7), Stack::new(BLOCK_STONE, 9), Stack::new(BLOCK_RAW_MEAT, 1)];
    bury(&ctx, &handle, BLOCK_CACHE_BUNDLE, &stacks, BLOCK_SAND);
    // Every way a cell breaks into items comes through here, the spade's
    // last slice among them -- and the break path tells everybody "air"
    // after it, so the bundle comes back on the tick that follows.
    assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, BLOCK_AIR));
    crate::spawn_block_drop(&ctx, BLOCK_SAND, HOLE);
    assert!(ctx.caches.lock().unwrap().at(HOLE).is_none(), "a dug cache can be dug twice");
    let mut rng = Rng::seeded(1);
    tick(&ctx, 0.05, &mut rng);
    assert_eq!(ctx.world.cached_block(HOLE.0, HOLE.1, HOLE.2), Some(BLOCK_CACHE_BUNDLE), "the bundle is not back in the hole");
    let store = ctx.chests.lock().unwrap().contents(HOLE);
    assert_eq!(store.count(BLOCK_COPPER_INGOT), 7);
    assert_eq!(store.count(BLOCK_STONE), 9);
    assert_eq!(store.count(BLOCK_RAW_MEAT), 1);
    assert!(ctx.caches.lock().unwrap().is_empty(), "the cache is still listed after it was dug up");
}

#[test]
fn a_bundle_is_three_squares_and_a_pot_six_and_neither_takes_a_square_more() {
    let (ctx, _handle, _rx) = a_hunter();
    a_hole(&ctx);
    for (holder, slots) in [(BLOCK_CACHE_BUNDLE, 3usize), (BLOCK_CACHE_POT, 6usize)] {
        assert!(ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, holder));
        let roles = crate::roles_at(&ctx, HOLE);
        for slot in 0..slots {
            assert!(roles.accepts(slot, BLOCK_COPPER_INGOT), "{holder} refused its square {slot}");
        }
        assert!(!roles.accepts(slots, BLOCK_COPPER_INGOT), "{holder} took a square past its {slots}");
    }
}

#[test]
fn a_cache_is_still_there_after_the_server_is_saved_and_started_again() {
    let dir = std::env::temp_dir().join(format!("primitive-cache-restart-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    let settings = || crate::settings::ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: dir.display().to_string(),
        plugin_dir: String::new(),
        ..Default::default()
    };
    let pot = holding(BLOCK_CACHE_POT, &[Stack::new(BLOCK_COPPER_INGOT, 3)]);
    {
        let ctx = crate::test_context(settings(), crate::RunOptions::embedded());
        let pos = primitive_shared::types::ChunkPos::from_global(HOLE.0, HOLE.2).0;
        ctx.world.insert(ctx.world.generate(pos));
        ctx.world.set_block(HOLE.0, HOLE.1, HOLE.2, BLOCK_DIRT);
        ctx.caches.lock().unwrap().bury(HOLE, pot.clone());
        crate::run_command(&ctx, "/save", crate::logic::commands::Permission::Operator, None);
        assert!(dir.join("caches.bin").exists(), "the save did not write the caches");
    }
    let ctx = crate::test_context(settings(), crate::RunOptions::embedded());
    assert_eq!(ctx.caches.lock().unwrap().at(HOLE), Some(&pot), "the cache did not come back with the world");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn earth_put_on_an_open_hole_with_nothing_in_it_is_only_earth() {
    let (ctx, _handle, _rx) = a_hunter();
    a_hole(&ctx);
    assert!(!buries_here(&ctx, HOLE, BLOCK_DIRT), "an empty hole was taken for a cache");
    assert!(ctx.caches.lock().unwrap().is_empty());
}
