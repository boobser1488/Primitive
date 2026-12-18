use super::*;
use primitive_shared::animals::{butchering_stage, carcass_at_stage, Species};
use primitive_shared::inventory::Stack;
use primitive_shared::types::{
    block_kind, is_air, tool_durability, BlockId, BLOCK_AIR, BLOCK_CARCASS_DEER,
    BLOCK_STONE_AXE, BLOCK_FLINT_KNIFE, BLOCK_HIDE, BLOCK_RAW_MEAT, BLOCK_STONE,
    BLOCK_TALL_GRASS, BLOCK_TORCH, BLOCK_WATER,
};

/// The column the tests happen in: stone at 19, air above.
pub(crate) const FLOOR: i32 = 19;

/// A world with the origin chunk loaded and a player standing two
/// blocks from the column, with their pack and their outgoing queue
/// in the test's hands.
pub(crate) fn a_hunter() -> (
    Arc<Context>,
    Arc<players::PlayerHandle>,
    tokio::sync::mpsc::Receiver<players::Outgoing>,
) {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    // The chunk has to be *cached*, because `use_block` and
    // `lay_carcass` read the cache and refuse a cell nobody has
    // loaded -- which is what a real server does for a cell no
    // player is near.
    let chunk = ctx.world.generate(ChunkPos { x: 0, z: 0 });
    ctx.world.insert(chunk);
    for y in 0..primitive_shared::types::CHUNK_SIZE_Y as i32 {
        let block = if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR };
        assert!(ctx.world.set_block(0, y, 0, block));
    }
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget(chunk_rx);
    let feet = (0.5, f64::from(FLOOR) + 1.0, 2.5);
    let handle = Arc::new(players::PlayerHandle::new(
        1,
        "hunter".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        feet,
        crate::logic::anticheat::AntiCheat::new(
            crate::settings::AntiCheatSettings::default(),
            8,
            feet,
        ),
    ));
    (ctx, handle, rx)
}

pub(crate) fn hold(handle: &Arc<players::PlayerHandle>, stack: Option<Stack>) {
    let mut state = handle.state.lock().unwrap();
    state.selected_slot = 0;
    match stack {
        Some(stack) => {
            state.inventory.put_in_slot(0, stack);
        }
        None => {
            state.inventory.take_from(0, u32::MAX);
        }
    }
}

/// Everything lying on the ground, as (block, count), in spawn order.
pub(crate) fn on_the_ground(ctx: &Arc<Context>) -> Vec<(BlockId, u32)> {
    let items = ctx.items.lock().unwrap();
    items.iter().map(|item| (item.block, item.count)).collect()
}

/// Swings at `id` until it dies, resetting the swing cooldown
/// between blows the way a second of waiting would -- and then lets the
/// body finish going down, which is when its carcass is laid.
fn kill(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, id: primitive_shared::protocol::EntityId) {
    strike_down(ctx, handle, id);
    let_it_fall(ctx);
}

/// Swings at `id` until it dies, and no further: the body is still
/// falling (`animals::FALL_SECONDS`).
fn strike_down(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, id: primitive_shared::protocol::EntityId) {
    for _ in 0..50 {
        handle.state.lock().unwrap().last_swing = None;
        attack_animal(ctx, handle, id, None);
        if ctx.animals.lock().unwrap().is_empty() {
            return;
        }
    }
    panic!("fifty blows and it is still standing");
}

/// The tick loop's part of a death, for as long as a fall takes: the
/// bodies go down, and each that lands is laid as the loop lays it.
pub(crate) fn let_it_fall(ctx: &Arc<Context>) {
    let mut elapsed = 0.0;
    while elapsed < animals::FALL_SECONDS + 0.2 {
        let fallen = {
            let mut animals = ctx.animals.lock().unwrap();
            animals.step(&*ctx.world, &[], 0.05, 0.5);
            animals.take_fallen()
        };
        for death in fallen {
            lay_carcass(ctx, death);
        }
        elapsed += 0.05;
    }
}

/// Everything the player was told: an `Error`'s English, and a
/// `Notice` by its code's name (`notice`), which is what a test can
/// hold now that the words are the client's.
pub(crate) fn errors(rx: &mut tokio::sync::mpsc::Receiver<players::Outgoing>) -> Vec<String> {
    let mut out = Vec::new();
    while let Ok(msg) = rx.try_recv() {
        match msg {
            players::Outgoing::Message(ServerMessage::Error(text)) => out.push(text),
            players::Outgoing::Message(ServerMessage::Notice { what }) => out.push(format!("{what:?}")),
            players::Outgoing::Message(ServerMessage::Said { said, .. }) => out.push(format!("{:?}", said.what)),
            _ => {}
        }
    }
    out
}

#[test]
fn a_spear_kill_lays_its_carcass_once_and_only_after_the_body_has_fallen() {
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    let id = ctx
        .animals
        .lock()
        .unwrap()
        .spawn(Species::Deer, (0.5, FLOOR as f32 + 1.0, 0.5))
        .expect("a deer");
    strike_down(&ctx, &handle, id);
    // Dead, and still going down: nothing in the cell yet, and the body is
    // still what everybody is sent.
    assert!(is_air(ctx.world.cached_block(0, FLOOR + 1, 0).expect("loaded")), "the carcass came before the fall");
    assert!(ctx.animals.lock().unwrap().states().iter().any(|s| s.id == id), "the body vanished at the blow");
    let_it_fall(&ctx);
    assert_eq!(block_kind(ctx.world.cached_block(0, FLOOR + 1, 0).expect("loaded")), BLOCK_CARCASS_DEER);
    // ...and once: more ticks lay nothing more.
    let_it_fall(&ctx);
    assert_eq!(ctx.metrics.block_edits.load(Ordering::Relaxed), 1, "the carcass was laid twice");
    assert!(on_the_ground(&ctx).is_empty(), "a heap came with the carcass");
}

#[test]
fn a_hive_comes_down_when_the_log_it_hangs_on_is_cut_out_of_the_trunk() {
    use primitive_shared::types::{hive_against, BLOCK_LOG, BLOCK_WILD_HIVE};
    let (ctx, _handle, _rx) = a_hunter();
    // A trunk, and a hive on its east side -- stuck to the wall to its
    // west, which is the trunk.
    for y in FLOOR + 1..=FLOOR + 6 {
        assert!(ctx.world.set_block(0, y, 0, BLOCK_LOG));
    }
    let at = (1, FLOOR + 4, 0);
    let hive = hive_against(BLOCK_WILD_HIVE, primitive_shared::types::Facing::West);
    assert_eq!(primitive_shared::types::hive_side(hive).step(), (-1, 0));
    assert!(ctx.world.set_block(at.0, at.1, at.2, hive));
    // The log at the hive's height cut out by hand, the trunk over it
    // still standing: the comb has nothing left to stick to.
    assert!(ctx.world.set_block(0, FLOOR + 4, 0, BLOCK_AIR));
    collapse_unsupported(&ctx, 0, FLOOR + 4, 0);
    assert_eq!(ctx.world.cached_block(at.0, at.1, at.2), Some(BLOCK_AIR), "the hive hung on in the air");
}

#[test]
fn a_bine_of_hop_comes_down_whole_when_the_leaf_it_hangs_from_goes() {
    use primitive_shared::types::{BLOCK_HOP, BLOCK_LEAVES};
    let (ctx, _handle, _rx) = a_hunter();
    let top = FLOOR + 8;
    assert!(ctx.world.set_block(0, top, 0, BLOCK_LEAVES));
    for y in top - 4..top {
        assert!(ctx.world.set_block(0, y, 0, BLOCK_HOP));
    }
    assert!(ctx.world.set_block(0, top, 0, BLOCK_AIR));
    let fallen = collapse_unsupported(&ctx, 0, top, 0);
    assert_eq!(fallen.len(), 4, "{} cells of a four-cell bine came down", fallen.len());
    for y in top - 4..top {
        assert_eq!(ctx.world.cached_block(0, y, 0), Some(BLOCK_AIR), "hop left hanging at y={y}");
    }
}

#[test]
fn a_crown_cut_off_its_last_log_does_not_hang_in_the_air() {
    use primitive_shared::types::{BLOCK_LEAVES, BLOCK_LOG};
    let (ctx, _handle, _rx) = a_hunter();
    let top = FLOOR + 6;
    // In the middle of the one chunk the fixture loads, with the air
    // round it cleared of whatever the generator put there.
    let (cx, cz) = (8, 8);
    for x in cx - 3..=cx + 3 {
        for z in cz - 3..=cz + 3 {
            for y in top - 2..=top + 3 {
                assert!(ctx.world.set_block(x, y, z, BLOCK_AIR));
            }
        }
    }
    // A crown on a trunk whose foot is gone already -- the logs taken from
    // the top down, by somebody up a ladder -- and the last log now cut.
    for x in cx - 1..=cx + 1 {
        for z in cz - 1..=cz + 1 {
            assert!(ctx.world.set_block(x, top + 1, z, BLOCK_LEAVES));
        }
    }
    assert!(ctx.world.set_block(cx, top, cz, BLOCK_LOG));
    assert!(ctx.world.set_block(cx, top, cz, BLOCK_AIR));
    assert_eq!(drop_orphaned_crown(&ctx, (cx, top, cz)), 9);
    for x in cx - 1..=cx + 1 {
        for z in cz - 1..=cz + 1 {
            assert_eq!(ctx.world.cached_block(x, top + 1, z), Some(BLOCK_AIR), "a leaf left at ({x}, {z})");
        }
    }
}

#[test]
fn a_killed_deer_leaves_a_carcass_where_it_fell_rather_than_a_heap() {
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    let id = ctx
        .animals
        .lock()
        .unwrap()
        .spawn(Species::Deer, (0.5, FLOOR as f32 + 1.0, 0.5))
        .expect("a deer");

    kill(&ctx, &handle, id);

    let cell = ctx.world.cached_block(0, FLOOR + 1, 0).expect("loaded");
    assert_eq!(block_kind(cell), BLOCK_CARCASS_DEER, "no carcass at its feet");
    assert_eq!(butchering_stage(cell), 0, "a fresh carcass has had nothing cut");
    assert!(
        on_the_ground(&ctx).is_empty(),
        "the old heap turned up beside the carcass: {:?}",
        on_the_ground(&ctx)
    );
    // ...and it is a block edit like any other: counted, and
    // therefore saved.
    assert_eq!(ctx.metrics.block_edits.load(Ordering::Relaxed), 1);
}

#[test]
fn an_animal_that_dies_in_a_pool_lies_on_its_bed_and_one_with_no_bed_leaves_its_meat() {
    // **The rule this test held has moved, on purpose.** It used to say
    // that water gives the heap, because a cell of water was not a cell
    // a carcass could lie in -- and a deer shot while wading turned into
    // meat and guts the moment it fell, hide and sinew and bone lost with
    // it. Water is a place to lie now (`carcass_cell`), so a pool with a
    // bed holds the body; the heap is what is left when there is no bed
    // within the search, which is the open sea and a column nobody has
    // loaded.
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    for y in (FLOOR - 3)..=(FLOOR + 1) {
        assert!(ctx.world.set_block(0, y, 0, BLOCK_WATER));
    }
    let id = ctx
        .animals
        .lock()
        .unwrap()
        .spawn(Species::Hare, (0.5, FLOOR as f32 + 1.0, 0.5))
        .expect("a hare");

    kill(&ctx, &handle, id);

    let bed = (FLOOR - 8..=FLOOR + 2)
        .filter_map(|y| ctx.world.cached_block(0, y, 0).map(|block| (y, block)))
        .find(|(_, block)| Species::of_carcass(*block).is_some());
    let (y, _) = bed.expect("the body sank and lay on nothing");
    assert!(
        ctx.world.cached_block(0, y - 1, 0).is_some_and(primitive_shared::types::has_full_top),
        "the carcass at y={y} is lying on water rather than on the bed"
    );
    assert!(on_the_ground(&ctx).is_empty(), "the body was laid *and* spilled as a heap");
}

#[test]
fn lying_down_stops_the_world_moving_you_and_getting_up_starts_it_again() {
    // **The state a player must never be stuck in.** Sleep takes
    // their controls away -- the server stops reading transforms
    // entirely -- so the way *out* has to be something a sleeping
    // client can still do. It is the same right click on the same
    // bed, which is why this is a toggle rather than a refusal.
    let (ctx, handle, _rx) = a_hunter();
    let at = (0, FLOOR + 1, 0);
    assert!(ctx
        .world
        .set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));

    use_block(&ctx, &handle, at);
    assert_eq!(
        handle.state.lock().unwrap().sleeping_in,
        Some(at),
        "a right click on a bed did not put the player in it"
    );
    use_block(&ctx, &handle, at);
    assert_eq!(
        handle.state.lock().unwrap().sleeping_in,
        None,
        "the same click did not get them up again"
    );
}

/// Health lost to `count` stings once the venom has run its course.
fn after_the_venom(count: u8) -> f32 {
    let (_ctx, handle, _rx) = a_hunter();
    let full = handle.state.lock().unwrap().vitals.health();
    sting_player(&handle, count);
    for _ in 0..120 {
        let _ = handle.state.lock().unwrap().vitals.sicken(1.0);
    }
    let state = handle.state.lock().unwrap();
    assert!(!state.vitals.is_dead(), "{count} stings killed a healthy player");
    full - state.vitals.health()
}

#[test]
fn a_player_with_smoke_at_the_hive_is_stung_less_than_one_without() {
    use primitive_shared::bees::{hive_holding, stings, HIVE_FULL, SMOKE_REACH};
    use primitive_shared::types::{BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_TORCH, BLOCK_TORCH_LIT};
    let (ctx, _handle, _rx) = a_hunter();
    let hive = (8, FLOOR + 6, 8);
    for dy in -SMOKE_REACH..=SMOKE_REACH {
        for dz in -SMOKE_REACH..=SMOKE_REACH {
            for dx in -SMOKE_REACH..=SMOKE_REACH {
                assert!(ctx.world.set_block(hive.0 + dx, hive.1 + dy, hive.2 + dz, BLOCK_AIR));
            }
        }
    }
    assert!(ctx.world.set_block(hive.0, hive.1, hive.2, hive_holding(HIVE_FULL)));
    assert!(!hive_is_smoked(&ctx, hive, None), "a hive in clear air was smoked");
    assert!(!hive_is_smoked(&ctx, hive, Some(BLOCK_TORCH)), "an unlit torch smoked a hive");
    assert!(hive_is_smoked(&ctx, hive, Some(BLOCK_TORCH_LIT)), "a torch in the hand did not smoke the hive");
    let under = (hive.0, hive.1 - SMOKE_REACH, hive.2);
    assert!(ctx.world.set_block(under.0, under.1, under.2, BLOCK_CAMPFIRE));
    assert!(!hive_is_smoked(&ctx, hive, None), "a cold fire smoked the hive");
    assert!(ctx.world.set_block(under.0, under.1, under.2, BLOCK_CAMPFIRE_LIT));
    assert!(hive_is_smoked(&ctx, hive, None), "a fire under the tree did not smoke the hive");

    // ...and what that is worth, in health, on a robbed hive in summer.
    let robbed = hive_holding(0);
    let bare = after_the_venom(stings(robbed, false, 25.0));
    let smoked = after_the_venom(stings(robbed, true, 25.0));
    assert!(smoked < bare, "smoke saved nothing: {smoked} against {bare}");
    assert!(smoked > 0.0, "a smoked raid cost nothing at all");
}

/// **A hive goes with the tree it grew on, and the honey with it.**
///
/// Nothing holds a hive up (`blocks`, `propped: false`), so felling the
/// trunk under one used to leave the comb hanging in the air over an
/// empty stump -- still filling on the growth clock, still stinging
/// whoever climbed to it, stuck to a tree that was lying on the ground
/// beside it. `felling::take_the_hives` brings it down and this is the
/// other half: what was in it lands with the timber rather than being
/// deleted by the axe.
#[test]
fn felling_the_tree_a_hive_hangs_on_puts_its_honey_on_the_ground_with_the_timber() {
    use primitive_shared::bees::{hive_holding, HIVE_FULL};
    use primitive_shared::types::{hive_against, Facing, BLOCK_HONEY, BLOCK_LOG};

    let (ctx, handle, _rx) = a_hunter();
    // A bare trunk well away from the player, its foot already cut, with
    // a full hive on the east wall of the log at FLOOR + 5.
    let stump = (8, FLOOR + 1, 8);
    // Cleared wide enough that whatever the generator put here is not
    // read as a second tree: `fell` asks the cells round the cut before
    // it asks anything else (`fell_branches`).
    for y in FLOOR + 1..=FLOOR + 8 {
        for dz in -2..=2 {
            for dx in -2..=2 {
                assert!(ctx.world.set_block(stump.0 + dx, y, stump.2 + dz, BLOCK_AIR));
            }
        }
    }
    for y in FLOOR + 2..=FLOOR + 6 {
        assert!(ctx.world.set_block(stump.0, y, stump.2, BLOCK_LOG));
    }
    let comb = (stump.0 + 1, FLOOR + 5, stump.2);
    assert!(ctx.world.set_block(comb.0, comb.1, comb.2, hive_against(hive_holding(HIVE_FULL), Facing::West)));

    assert!(fell_tree(&ctx, stump, Some(&handle)) > 0, "the trunk did not come down");

    assert!(
        ctx.world.cached_block(comb.0, comb.1, comb.2).is_some_and(is_air),
        "the comb was left hanging in the air over the stump"
    );
    let honey: u32 = on_the_ground(&ctx)
        .into_iter()
        .filter(|&(block, _)| block_kind(block) == BLOCK_HONEY)
        .map(|(_, count)| count)
        .sum();
    assert_eq!(u32::from(HIVE_FULL), honey, "a full hive felled with its tree gave {honey} honey");
}

#[test]
fn stings_never_kill_a_healthy_player_in_one_raid_and_never_take_the_last_of_anybodys_health() {
    use primitive_shared::bees::{hive_holding, stings, HIVE_FULL};
    // The worst raid there is: the empty comb taken apart, bare-handed, in
    // the heat. Under a third of a healthy player, venom included.
    let worst = (0..=HIVE_FULL).map(|h| stings(hive_holding(h), false, 35.0)).max().unwrap();
    let lost = after_the_venom(worst);
    assert!(lost < survival::MAX_HEALTH / 3.0, "the worst raid took {lost} health");
    assert!(lost >= 2.0, "the worst raid took only {lost}: nobody would bring a torch");

    // ...and a player already low is held at the floor, venom and all.
    let (_ctx, handle, _rx) = a_hunter();
    let to_three = handle.state.lock().unwrap().vitals.health() - 3.0;
    let _ = handle.state.lock().unwrap().vitals.hurt(to_three, "a test");
    sting_player(&handle, worst);
    sting_player(&handle, worst);
    for _ in 0..120 {
        let _ = handle.state.lock().unwrap().vitals.sicken(1.0);
    }
    let health = handle.state.lock().unwrap().vitals.health();
    assert!(health >= BEE_STING_FLOOR - 1e-3, "two raids took a weak player to {health}");
}

/// A stone floor three by three at the origin with air over it, so a
/// bed has a second cell, a sleeper has somewhere beside it to stand,
/// and nothing the generator happened to put there decides a test.
#[test]
fn a_nettle_stings_a_bare_hand_and_not_a_knife_and_never_takes_the_last_of_a_players_health() {
    use primitive_shared::types::{BLOCK_FLINT_KNIFE, BLOCK_NETTLE, BLOCK_TALL_GRASS};
    let (_ctx, handle, _rx) = a_hunter();
    let health = || handle.state.lock().unwrap().vitals.health();
    let full = health();
    sting_from_nettle(&handle, BLOCK_NETTLE, None);
    assert_eq!(health(), full - NETTLE_STING, "a nettle pulled up by hand did not sting");
    sting_from_nettle(&handle, BLOCK_NETTLE, Some(BLOCK_FLINT_KNIFE));
    assert_eq!(health(), full - NETTLE_STING, "a nettle cut with a knife stung");
    sting_from_nettle(&handle, BLOCK_TALL_GRASS, None);
    assert_eq!(health(), full - NETTLE_STING, "a tuft of grass stung");
    // Read before the lock is taken to hurt: the guard lives for the whole
    // statement, and asking `health()` inside it locks the same mutex again.
    let down_to_two = health() - NETTLE_STING * 2.0;
    let _ = handle.state.lock().unwrap().vitals.hurt(down_to_two, "a test");
    let low = health();
    sting_from_nettle(&handle, BLOCK_NETTLE, None);
    assert_eq!(health(), low, "a nettle took the last of a player's health");
}

fn a_bare_room(ctx: &Arc<Context>) {
    for x in 0..3 {
        for z in 0..3 {
            for y in (FLOOR - 1)..(FLOOR + 5) {
                let block = if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR };
                assert!(ctx.world.set_block(x, y, z, block));
            }
        }
    }
}

#[test]
fn a_bed_broken_at_either_end_takes_its_other_half_and_gives_one_bed() {
    // **One item in, one item out, and never half a bed left behind.**
    // A bed is placed as two cells from one bed (`types::BED_HEAD`);
    // breaking the half a player swung at gives the bed, and the other
    // half must go with it and give nothing -- or a bed broken at its
    // foot left a pillow on the floor that slept as well as a whole one.
    use primitive_shared::types::{bed_half, bed_partner, block_kind, Facing, BLOCK_BED};
    for break_head in [false, true] {
        let (ctx, _handle, _rx) = a_hunter();
        a_bare_room(&ctx);
        let foot_at = (1, FLOOR + 1, 0);
        let foot = bed_half(Facing::North, false);
        let (head_at, head) = bed_partner(foot_at, foot).unwrap();
        assert!(ctx.world.set_block(foot_at.0, foot_at.1, foot_at.2, foot));
        assert!(ctx.world.set_block(head_at.0, head_at.1, head_at.2, head));

        let (at, broken) = if break_head { (head_at, head) } else { (foot_at, foot) };
        assert!(ctx.world.set_block(at.0, at.1, at.2, BLOCK_AIR));
        spawn_block_drop(&ctx, broken, at);
        break_bed_partner(&ctx, at, broken);

        for cell in [foot_at, head_at] {
            assert_eq!(
                ctx.world.cached_block(cell.0, cell.1, cell.2),
                Some(BLOCK_AIR),
                "breaking the {} left half a bed at {cell:?}",
                if break_head { "head" } else { "foot" }
            );
        }
        let beds: u32 = on_the_ground(&ctx)
            .iter()
            .filter(|(block, _)| block_kind(*block) == BLOCK_BED)
            .map(|(_, count)| count)
            .sum();
        assert_eq!(beds, 1, "a broken bed gave {beds} beds");
    }
}

#[test]
fn a_door_comes_down_whole_from_either_half_or_its_floor_and_gives_one_door() {
    // Three ways a door stops being a door -- a swing at the bottom, a
    // swing at the top, the floor dug out from under it -- and each has
    // to take both halves and pay out one door. The third paid two: the
    // collapse read the column before it changed and wrote air over the
    // top half its partner rule had already taken (`collapse_unsupported`).
    use primitive_shared::types::{block_kind, door_partner, door_swung, faced, Facing, BLOCK_DOOR};
    for way in ["bottom", "top", "floor"] {
        for open in [false, true] {
            let (ctx, _handle, _rx) = a_hunter();
            a_bare_room(&ctx);
            let at = (1, FLOOR + 1, 1);
            let mut lower = faced(BLOCK_DOOR, Facing::South);
            if open {
                lower = door_swung(lower);
            }
            let (top_at, top) = door_partner(at, lower).unwrap();
            assert!(ctx.world.set_block(at.0, at.1, at.2, lower));
            assert!(ctx.world.set_block(top_at.0, top_at.1, top_at.2, top));
            match way {
                "floor" => {
                    assert!(ctx.world.set_block(at.0, FLOOR, at.2, BLOCK_AIR));
                    collapse_unsupported(&ctx, at.0, FLOOR, at.2);
                }
                _ => {
                    let (cell, broken) = if way == "top" { (top_at, top) } else { (at, lower) };
                    assert!(ctx.world.set_block(cell.0, cell.1, cell.2, BLOCK_AIR));
                    spawn_block_drop(&ctx, broken, cell);
                    break_bed_partner(&ctx, cell, broken);
                }
            }
            for cell in [at, top_at] {
                assert_eq!(ctx.world.cached_block(cell.0, cell.1, cell.2), Some(BLOCK_AIR), "{way}, open {open}: half a door left at {cell:?}");
            }
            let doors: u32 = on_the_ground(&ctx)
                .iter()
                .filter(|(block, _)| block_kind(*block) == BLOCK_DOOR)
                .map(|(_, count)| count)
                .sum();
            assert_eq!(doors, 1, "{way}, open {open}: a fallen door gave {doors} doors");
        }
    }
}

#[test]
fn a_right_click_at_either_half_swings_the_whole_door_and_nothing_but_its_own_half() {
    // The swing takes the clicked half's partner and nothing else: a
    // stranger's half over it -- shut over an open bottom -- is left as
    // it is.
    use primitive_shared::types::{door_partner, door_swung, faced, Facing, BLOCK_DOOR};
    let (ctx, handle, _rx) = a_hunter();
    a_bare_room(&ctx);
    let at = (1, FLOOR + 1, 1);
    let lower = faced(BLOCK_DOOR, Facing::East);
    let (top_at, top) = door_partner(at, lower).unwrap();
    assert!(ctx.world.set_block(at.0, at.1, at.2, lower));
    assert!(ctx.world.set_block(top_at.0, top_at.1, top_at.2, top));
    let hanging = |ctx: &Arc<Context>| (ctx.world.cached_block(at.0, at.1, at.2), ctx.world.cached_block(top_at.0, top_at.1, top_at.2));
    use_block(&ctx, &handle, top_at);
    assert_eq!(hanging(&ctx), (Some(door_swung(lower)), Some(door_swung(top))), "a click at the top did not open both halves");
    use_block(&ctx, &handle, at);
    assert_eq!(hanging(&ctx), (Some(lower), Some(top)), "a click at the bottom did not shut both halves");
    // A top that is not this bottom's partner stays put.
    assert!(ctx.world.set_block(top_at.0, top_at.1, top_at.2, door_swung(top)));
    use_block(&ctx, &handle, at);
    assert_eq!(hanging(&ctx), (Some(door_swung(lower)), Some(door_swung(top))), "a stranger's half swung with the door");
}

#[test]
fn a_sleeper_lies_across_the_whole_bed_from_either_end_and_gets_up_beside_it() {
    // Three things that were each wrong. The body was put in the middle
    // of the *cell* clicked, so on a bed two cells long it lay with its
    // head over the floor. Getting up left it there, on the mattress --
    // with a headboard through its shoulders against a wall. And the
    // toggle compared the cell clicked, so the foot of the bed you were
    // asleep in put you to sleep a second time.
    use primitive_shared::types::{bed_half, bed_partner, Facing};
    let (ctx, handle, _rx) = a_hunter();
    a_bare_room(&ctx);
    let foot_at = (1, FLOOR + 1, 0);
    let foot = bed_half(Facing::North, false);
    let (head_at, head) = bed_partner(foot_at, foot).unwrap();
    assert!(ctx.world.set_block(foot_at.0, foot_at.1, foot_at.2, foot));
    assert!(ctx.world.set_block(head_at.0, head_at.1, head_at.2, head));

    use_block(&ctx, &handle, foot_at);
    let (position, yaw, sleeping) = {
        let state = handle.state.lock().unwrap();
        (state.position, state.yaw, state.sleeping_in)
    };
    assert_eq!(sleeping, Some(head_at), "the bed is not known by its head");
    let middle = (1.5, (foot_at.2 + head_at.2) as f32 * 0.5 + 0.5);
    assert!(
        (position.0 - middle.0).abs() < 1e-3 && (position.2 - f64::from(middle.1)).abs() < 1e-3,
        "a sleeper lies at {position:?}, not across the seam at {middle:?}"
    );
    let toward_head = ((head_at.0 - foot_at.0) as f32, (head_at.2 - foot_at.2) as f32);
    assert!(
        yaw.cos() * toward_head.0 + yaw.sin() * toward_head.1 > 0.99,
        "a sleeper's head points along {yaw}, not toward the head of the bed"
    );

    // The other end of the same bed is the same bed.
    use_block(&ctx, &handle, head_at);
    let (position, sleeping) = {
        let state = handle.state.lock().unwrap();
        (state.position, state.sleeping_in)
    };
    assert_eq!(sleeping, None, "the head of the bed you are asleep in did not get you up");
    let stood_in = (position.0.floor() as i32, position.1.floor() as i32, position.2.floor() as i32);
    assert!(
        stood_in != foot_at && stood_in != head_at,
        "got up at {position:?}, inside the bed"
    );
    assert_eq!(position.1, f64::from((FLOOR + 1) as f32), "got up standing on nothing, or on the bed");
    assert!(body_fits(&ctx, primitive_shared::geometry::narrow(position)), "got up inside something at {position:?}");
}

#[test]
fn sitting_puts_you_on_the_seat_and_the_same_click_stands_you_up() {
    // Sitting used to be a claim and a line of chat: the player stood
    // where they had clicked from and nobody, themselves included, saw
    // them sit. The body goes onto the seat now -- and a stool with a
    // shelf over it, where a seated body would be inside the shelf, is
    // refused rather than sat in.
    use primitive_shared::types::BLOCK_STOOL;
    let (ctx, handle, mut rx) = a_hunter();
    a_bare_room(&ctx);
    let at = (1, FLOOR + 1, 1);
    assert!(ctx.world.set_block(at.0, at.1, at.2, BLOCK_STOOL));

    use_block(&ctx, &handle, at);
    let (position, seat) = {
        let state = handle.state.lock().unwrap();
        (state.position, state.sitting_on)
    };
    assert_eq!(seat, Some(at), "a click on a stool did not sit the player on it");
    assert_eq!(
        position,
        (1.5, f64::from((FLOOR + 1) as f32 + primitive_shared::types::collision_height(BLOCK_STOOL)), 1.5),
        "the sitter is not on the seat"
    );
    use_block(&ctx, &handle, at);
    assert_eq!(handle.state.lock().unwrap().sitting_on, None, "the same click did not stand them up");

    // A shelf at head height over the stool.
    assert!(ctx.world.set_block(at.0, at.1 + 2, at.2, BLOCK_STONE));
    let _ = errors(&mut rx);
    use_block(&ctx, &handle, at);
    assert_eq!(handle.state.lock().unwrap().sitting_on, None, "sat with a stone through the head");
    assert!(
        errors(&mut rx).iter().any(|e| e == "NoRoomToSit"),
        "a refused seat said nothing"
    );
}

#[test]
fn a_night_that_starves_a_sleeper_to_death_is_a_death_and_not_immortality() {
    // The report: lay down, felt a blow, woke at zero health and could
    // not be hurt again. The night's hunger killed the sleeper and the
    // death was never reported. Here the body goes to bed nearly spent,
    // the stomach and the waterskin run out overnight, and the night
    // has to end in a `Died` the client can put a screen up for.
    let (ctx, handle, mut rx) = a_hunter();
    let at = (0, FLOOR + 1, 0);
    assert!(ctx
        .world
        .set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
    ctx.clock.set_time_of_day(0.8);
    {
        let mut state = handle.state.lock().unwrap();
        state.vitals.set_nourishment(1.0);
        state.vitals.set_hydration(1.0);
    }
    use_block(&ctx, &handle, at);
    assert!(handle.state.lock().unwrap().sleeping_in.is_some(), "a fed player could not lie down");
    {
        // Nearly spent, and hurt a while ago rather than just now, so
        // nothing about the night wakes them before it is over -- and
        // days into an empty stomach already, so the night's hunger is
        // the kind that takes health (`food::STARVATION_GRACE_DAYS`).
        let mut state = handle.state.lock().unwrap();
        state.vitals.hurt(survival::MAX_HEALTH - 0.5, "a test");
        state.vitals.spend_the_grace();
        // Seeded, because the starvation rolls are seeded from the wall
        // clock otherwise and a night of misses left the sleeper alive
        // now and then -- the red full run that passed on its own.
        state.vitals.set_hunger_seed(7);
    }
    while rx.try_recv().is_ok() {}

    sleep_through_to_dawn(&ctx, std::slice::from_ref(&handle));

    assert!(handle.state.lock().unwrap().vitals.is_dead(), "a night with nothing to eat left 0.5 health");
    let mut died = false;
    while let Ok(msg) = rx.try_recv() {
        died |= matches!(msg, players::Outgoing::Message(ServerMessage::Died { .. }));
    }
    assert!(died, "the sleeper died in the night and the client was never told");
}

#[test]
fn the_night_waits_for_every_sleepers_screen_to_go_dark_and_passes_once() {
    // **The report**: "при сне игрок сразу встает и не засыпает". The
    // night passed on the first tick everybody was in bed -- the tick
    // after lying down, in singleplayer -- and stood the sleeper up. It
    // must wait out the fade, and a sleeper the morning left lying in
    // bed must not sleep the next day through on the tick after.
    use primitive_shared::body::NIGHT_PASSES_AFTER_SECONDS;
    let (ctx, handle, _rx) = a_hunter();
    let handles = [Arc::clone(&handle)];
    assert!(!night_may_pass(&handles), "the night passed with nobody asleep");
    let at = (0, FLOOR + 1, 0);
    assert!(ctx
        .world
        .set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
    ctx.clock.set_time_of_day(0.8);
    use_block(&ctx, &handle, at);
    assert!(handle.state.lock().unwrap().sleeping_in.is_some(), "could not lie down");
    assert!(
        !night_may_pass(&handles),
        "the night passed the moment the sleeper lay down, before the screen could go dark"
    );

    handle.state.lock().unwrap().asleep_since = Some(
        std::time::Instant::now() - std::time::Duration::from_secs_f32(NIGHT_PASSES_AFTER_SECONDS + 0.1),
    );
    assert!(night_may_pass(&handles), "a sleeper whose screen is dark still waits for the night");
    sleep_through_to_dawn(&ctx, &handles);
    assert_eq!(handle.state.lock().unwrap().sleeping_in, Some(at), "morning stood the sleeper up");
    assert!(
        !night_may_pass(&handles),
        "a sleeper left lying at dawn would sleep the next day through as well"
    );
}

/// A floor of stone a dozen blocks round the origin, open sky over it,
/// on chunks that are loaded: somewhere for a pack to be put down.
fn a_clearing(ctx: &Arc<Context>) {
    for (cx, cz) in [(-1, -1), (-1, 0), (0, -1)] {
        let chunk = ctx.world.generate(ChunkPos { x: cx, z: cz });
        ctx.world.insert(chunk);
    }
    for x in -12..=12 {
        for z in -12..=12 {
            for y in FLOOR - 2..FLOOR + 12 {
                let block = if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR };
                assert!(ctx.world.set_block(x, y, z, block), "({x}, {y}, {z}) is not loaded");
            }
        }
    }
}

/// Lies the hunter down in a bed in the open at dusk, with the night's
/// roll rigged to `dice`, and lets the night try to pass.
fn a_night_out(dice: f32) -> (Arc<Context>, Arc<players::PlayerHandle>, Vec<String>) {
    let (ctx, handle, mut rx) = a_hunter();
    a_clearing(&ctx);
    let at = (0, FLOOR + 1, 0);
    assert!(ctx.world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
    ctx.clock.set_time_of_day(0.8);
    use_block(&ctx, &handle, at);
    assert!(handle.state.lock().unwrap().sleeping_in.is_some(), "could not lie down");
    ctx.animals.lock().unwrap().set_sleeper_dice(Some(dice));
    let _ = errors(&mut rx);
    pass_the_night(&ctx, std::slice::from_ref(&handle));
    let said = errors(&mut rx);
    (ctx, handle, said)
}

#[test]
fn a_sleeper_the_night_finds_in_the_open_wakes_before_dawn_on_their_feet_with_wolves_about() {
    let (ctx, handle, said) = a_night_out(0.0);
    let wolves = ctx.animals.lock().unwrap().positions_of(primitive_shared::animals::Species::Wolf);
    assert_eq!(wolves.len(), 2, "the night found the sleeper and sent no pair of wolves");
    assert!(said.iter().any(|s| s == "WokenByWolves"), "the sleeper was not told what woke them: {said:?}");
    assert_eq!(handle.state.lock().unwrap().sleeping_in, None, "woken by wolves and left lying in bed");
    let now = ctx.clock.time_of_day();
    assert!(
        logic::animals::is_night(now) && (now - 0.8).rem_euclid(1.0) > 0.01,
        "the night was not cut short where the wolves came: it is {now}"
    );
}

#[test]
fn a_sleeper_beside_a_lit_fire_sleeps_to_dawn_whatever_the_night_would_do() {
    // The roll rigged to the worst there is, and the bed's own odds
    // asked: a lit fire two blocks off makes them nought
    // (`found_asleep_odds`), so the night passes whatever the dice say.
    let (ctx, handle, said) = {
        let (ctx, handle, mut rx) = a_hunter();
        a_clearing(&ctx);
        let at = (0, FLOOR + 1, 0);
        assert!(ctx.world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
        assert!(ctx.world.set_block(-2, FLOOR + 1, 0, primitive_shared::types::BLOCK_CAMPFIRE_LIT));
        ctx.clock.set_time_of_day(0.8);
        use_block(&ctx, &handle, at);
        ctx.animals.lock().unwrap().set_sleeper_dice(Some(0.0));
        let _ = errors(&mut rx);
        pass_the_night(&ctx, std::slice::from_ref(&handle));
        let said = errors(&mut rx);
        (ctx, handle, said)
    };
    assert!(ctx.animals.lock().unwrap().positions_of(primitive_shared::animals::Species::Wolf).is_empty());
    assert!(!said.iter().any(|s| s == "WokenByWolves"), "woken by wolves beside a lit fire");
    assert!((ctx.clock.time_of_day() - DAWN).abs() < 1e-4, "the night by the fire did not pass to dawn");
    assert!(handle.state.lock().unwrap().sleeping_in.is_some(), "the morning by the fire stood the sleeper up");
}

#[test]
fn a_night_the_odds_spare_passes_to_dawn_as_it_always_did() {
    // A roll just over the open's odds (`FOUND_IN_THE_OPEN`): the bet
    // came off.
    let (ctx, handle, said) = a_night_out(primitive_shared::animals::FOUND_IN_THE_OPEN + 0.01);
    assert!(ctx.animals.lock().unwrap().positions_of(primitive_shared::animals::Species::Wolf).is_empty());
    assert!(!said.iter().any(|s| s == "WokenByWolves"), "{said:?}");
    assert!((ctx.clock.time_of_day() - DAWN).abs() < 1e-4, "a quiet night did not pass to dawn");
    assert!(handle.state.lock().unwrap().asleep_since.is_none(), "morning came and the sleeper is still asleep");
}

/// A room with no way into it round the cell `at`: two courses of wall
/// on the ring two cells out and a roof over the lot.
fn a_shut_room(ctx: &Arc<Context>, at: (i32, i32, i32)) {
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            for dy in 0..=1 {
                if dx.abs() == 2 || dz.abs() == 2 {
                    assert!(ctx.world.set_block(at.0 + dx, at.1 + dy, at.2 + dz, BLOCK_STONE));
                }
            }
            assert!(ctx.world.set_block(at.0 + dx, at.1 + 2, at.2 + dz, BLOCK_STONE));
        }
    }
}

#[test]
fn a_door_shut_a_moment_before_the_eyes_close_is_still_a_shut_door_to_the_night() {
    // The bed stands in a room with no way into it, and the survey the
    // server is carrying is the one taken out of doors -- which is what
    // a player who walks in, shuts the door behind them and clicks the
    // bed leaves behind, because the survey runs every
    // `comfort::SURVEY_SECONDS` and the night is judged
    // `body::NIGHT_PASSES_AFTER_SECONDS` after the eyes close. Judged
    // off that memory the wolves came through the wall.
    use primitive_shared::animals::Species;
    let (ctx, handle, mut rx) = a_hunter();
    a_clearing(&ctx);
    let at = (0, FLOOR + 1, 0);
    a_shut_room(&ctx, at);
    assert!(ctx.world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
    // Inside the room, within reach of the bed.
    handle.state.lock().unwrap().position = (0.5, f64::from(FLOOR) + 1.0, 1.5);
    ctx.clock.set_time_of_day(0.8);
    use_block(&ctx, &handle, at);
    assert!(handle.state.lock().unwrap().sleeping_in.is_some(), "could not lie down");
    handle.state.lock().unwrap().surroundings = primitive_shared::comfort::Surroundings::default();
    ctx.animals.lock().unwrap().set_sleeper_dice(Some(0.0));
    let _ = errors(&mut rx);

    pass_the_night(&ctx, std::slice::from_ref(&handle));

    let said = errors(&mut rx);
    assert!(
        ctx.animals.lock().unwrap().positions_of(Species::Wolf).is_empty(),
        "the night sent wolves into a room with no way into it"
    );
    assert!(!said.iter().any(|s| s == "WokenByWolves"), "{said:?}");
    assert!(
        (ctx.clock.time_of_day() - DAWN).abs() < 1e-4,
        "the night behind a shut door did not pass to dawn: it is {}",
        ctx.clock.time_of_day()
    );
}

#[test]
fn nobody_can_lie_down_on_an_empty_stomach_or_an_empty_waterskin() {
    for (food, water, says, code) in [(0.0, 50.0, "hungry", "TooHungryToSleep"), (50.0, 0.0, "thirsty", "TooThirstyToSleep")] {
        let (ctx, handle, mut rx) = a_hunter();
        let at = (0, FLOOR + 1, 0);
        assert!(ctx
            .world
            .set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
        {
            let mut state = handle.state.lock().unwrap();
            state.vitals.set_nourishment(food);
            state.vitals.set_hydration(water);
        }
        use_block(&ctx, &handle, at);
        assert_eq!(handle.state.lock().unwrap().sleeping_in, None, "slept while {says}");
        assert!(
            errors(&mut rx).iter().any(|e| e == code),
            "the refusal to sleep while {says} said nothing about it"
        );
    }
}

/// The bed used to answer every one of these with "you cannot sleep
/// while something is hurting you", because hunger, thirst, the cold,
/// the heat and bad water all went down the blow's path. A player who
/// crawled in out of a blizzard went looking for the animal.
#[test]
fn a_bed_says_what_is_actually_wrong_and_only_a_blow_is_called_a_blow() {
    use primitive_shared::body::{CHILLED, FREEZING, SCALDING};
    let at = (0, FLOOR + 1, 0);
    // The cold, the heat, and something with teeth.
    for (warmth, code) in [
        (FREEZING - 4.0, "TooColdToSleep"),
        (SCALDING + 4.0, "TooHotToSleep"),
    ] {
        let (ctx, handle, mut rx) = a_hunter();
        assert!(ctx.world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
        handle.state.lock().unwrap().vitals.set_warmth(warmth, 0.0);
        use_block(&ctx, &handle, at);
        assert_eq!(handle.state.lock().unwrap().sleeping_in, None, "slept at {warmth} degrees");
        let said = errors(&mut rx);
        assert!(said.iter().any(|e| e == code), "the bed said {said:?} at {warmth} degrees, not {code}");
        assert!(
            !said.iter().any(|e| e == "HurtCannotSleep"),
            "the weather was reported as something hitting the player",
        );
    }
    // ...and a blow still is one.
    {
        let (ctx, handle, mut rx) = a_hunter();
        assert!(ctx.world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
        handle.state.lock().unwrap().vitals.hurt(2.0, "a boar");
        use_block(&ctx, &handle, at);
        assert_eq!(handle.state.lock().unwrap().sleeping_in, None, "slept with a boar on them");
        assert!(errors(&mut rx).iter().any(|e| e == "HurtCannotSleep"), "a blow stopped saying it was one");
    }
    // Merely cold is a reason to go to bed, not a reason to be turned
    // away from it: the line is where the cold starts taking health.
    {
        let (ctx, handle, mut rx) = a_hunter();
        assert!(ctx.world.set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
        handle.state.lock().unwrap().vitals.set_warmth(CHILLED - 1.0, 0.0);
        use_block(&ctx, &handle, at);
        assert_eq!(
            handle.state.lock().unwrap().sleeping_in,
            Some(at),
            "a chilled player was turned away from a bed: {:?}",
            errors(&mut rx),
        );
    }
}

#[test]
fn a_night_in_a_bed_takes_the_tiredness_and_charges_for_the_hours() {
    // The bargain sleep makes, in one test: the night is *lived*
    // rather than skipped. Tiredness goes because that is what a
    // bed is for; hunger and thirst go down as well, because a
    // night that fed you would make a bed the answer to hunger.
    let (ctx, handle, _rx) = a_hunter();
    let at = (0, FLOOR + 1, 0);
    assert!(ctx
        .world
        .set_block(at.0, at.1, at.2, primitive_shared::types::BLOCK_BED));
    // Dusk, so there is a night to sleep through.
    ctx.clock.set_time_of_day(0.8);
    {
        let mut state = handle.state.lock().unwrap();
        state.vitals.set_fatigue(1.0);
    }
    use_block(&ctx, &handle, at);
    let (fed_before, watered_before) = {
        let state = handle.state.lock().unwrap();
        (state.vitals.nourishment(), state.vitals.hydration())
    };

    sleep_through_to_dawn(&ctx, std::slice::from_ref(&handle));

    let state = handle.state.lock().unwrap();
    // Woken, and left in the bed: the player gets up when they choose.
    assert_eq!(state.sleeping_in, Some(at), "morning stood the sleeper up out of their bed");
    assert!(state.asleep_since.is_none(), "morning came and the sleeper is still asleep");
    assert_eq!(state.vitals.fatigue(), 0.0, "a whole night in a bed left tiredness");
    assert!(
        state.vitals.nourishment() < fed_before,
        "the night was free: {} against {fed_before}",
        state.vitals.nourishment()
    );
    assert!(
        state.vitals.hydration() < watered_before,
        "nobody got thirsty overnight"
    );
    // ...and it is morning, which is the whole visible half of it.
    let hour = ctx.clock.time_of_day();
    assert!(
        (hour - 0.25).abs() < 0.01,
        "the clock woke up at {hour} rather than at dawn"
    );
}

#[test]
fn the_paste_comes_off_the_spear_on_the_thrust_that_lands_and_not_before() {
    // **What "one use" means, and where it is spent.** The fly
    // agaric lives in the weapon's own id; the server takes it off
    // when a blow lands, because the server is the only thing that
    // knows a blow landed. A miss must not spend it -- two
    // toadstools lost to a misjudged reach is the sort of thing a
    // player never forgives -- and the spear must keep its wear,
    // which is why this goes through `Inventory::retype_slot`
    // rather than through a take and an add.
    use primitive_shared::types::BLOCK_FLINT_SPEAR;
    let (ctx, handle, _rx) = a_hunter();
    let poisoned = primitive_shared::types::poisoned(BLOCK_FLINT_SPEAR);
    hold(&handle, Some(Stack::new(poisoned, 1)));
    let id = ctx
        .animals
        .lock()
        .unwrap()
        .spawn(Species::Hare, (0.5, FLOOR as f32 + 1.0, 40.0))
        .expect("a hare");

    // Out of reach: the swing lands on nothing.
    handle.state.lock().unwrap().last_swing = None;
    attack_animal(&ctx, &handle, id, None);
    assert_eq!(
        handle.state.lock().unwrap().inventory.block_in(0),
        Some(poisoned),
        "a swing at nothing wiped the paste off"
    );

    // ...and in reach, it is spent -- and the weapon is still the
    // same weapon, worn by exactly the one thrust.
    {
        let mut animals = ctx.animals.lock().unwrap();
        let hare = animals.find_mut_for_test(id).expect("the hare");
        hare.position = (0.5, f64::from(FLOOR as f32 + 1.0), 0.5);
    }
    handle.state.lock().unwrap().last_swing = None;
    attack_animal(&ctx, &handle, id, None);
    let state = handle.state.lock().unwrap();
    let stack = state.inventory.slots()[0].expect("the spear is still there");
    assert_eq!(stack.block, BLOCK_FLINT_SPEAR, "the paste is still on it");
    assert_eq!(stack.damage, 1, "the thrust did not wear the point");
}

#[test]
fn a_spear_cannot_strike_twice_within_a_second() {
    // The player's second, on the side that decides it. The client
    // waits all of it before starting another thrust; what is held
    // here is that a client which did not wait gets nothing for it,
    // and that one which did is not refused.
    use primitive_shared::combat::{COOLDOWN_SLACK_SECS, SPEAR_COOLDOWN_SECS};
    use primitive_shared::types::BLOCK_FLINT_SPEAR;
    use std::time::{Duration, Instant};
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_FLINT_SPEAR, 1)));
    // A bear, because it lives through a thrust: every blow that lands
    // wears the point by one, so the wear is the count of blows.
    let id = ctx
        .animals
        .lock()
        .unwrap()
        .spawn(Species::Bear, (0.5, FLOOR as f32 + 1.0, 0.5))
        .expect("a bear");
    let landed = || handle.state.lock().unwrap().inventory.slots()[0].expect("the spear").damage;
    let swung_ago = |seconds: f32| {
        let then = Instant::now()
            .checked_sub(Duration::from_secs_f32(seconds))
            .expect("a clock that has run for a second");
        handle.state.lock().unwrap().last_swing = Some(then);
    };

    handle.state.lock().unwrap().last_swing = None;
    attack_animal(&ctx, &handle, id, None);
    assert_eq!(landed(), 1, "the first thrust did not land");

    for early in [0.1, 0.5, SPEAR_COOLDOWN_SECS - COOLDOWN_SLACK_SECS - 0.02] {
        swung_ago(early);
        attack_animal(&ctx, &handle, id, None);
        assert_eq!(landed(), 1, "a second thrust {early}s after the first was taken");
    }

    swung_ago(SPEAR_COOLDOWN_SECS);
    attack_animal(&ctx, &handle, id, None);
    assert_eq!(landed(), 2, "a thrust a whole second after the last was refused");
}

#[test]
fn a_broken_turned_block_drops_the_plain_item_that_stacks_with_unplaced_ones() {
    // A kiln faced east is a kiln with two bits set. What comes out of
    // it has to be the kiln in the crafting menu, or a camp built
    // facing every way fills a pack with four kinds of kiln.
    use primitive_shared::types::{block_facing, faced, Facing, BLOCK_KILN};
    let (ctx, _handle, _rx) = a_hunter();
    let turned = faced(BLOCK_KILN, Facing::East);
    assert_eq!(block_facing(turned), Facing::East, "the kiln did not turn");
    spawn_block_drop(&ctx, turned, (0, FLOOR + 1, 0));
    let dropped = on_the_ground(&ctx);
    assert_eq!(dropped, vec![(BLOCK_KILN, 1)], "a kiln that faced east dropped something else");

    let mut pack = primitive_shared::inventory::Inventory::new();
    assert_eq!(pack.add(BLOCK_KILN, 1), 0);
    assert_eq!(pack.add(dropped[0].0, dropped[0].1), 0);
    let stacks: Vec<_> = pack.slots().iter().flatten().collect();
    assert_eq!(stacks.len(), 1, "a kiln that was put down and one that was not take two slots");
    assert_eq!(stacks[0].count, 2);
}

#[test]
fn a_knife_takes_a_carcass_apart_one_click_at_a_time_and_the_last_cut_takes_it_away() {
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    let at = (0, FLOOR + 1, 0);
    assert!(ctx.world.set_block(at.0, at.1, at.2, carcass_at_stage(Species::Deer, 0)));

    let cuts = Species::Deer.butchering();
    for (stage, &cut) in cuts.iter().enumerate() {
        use_block(&ctx, &handle, at);
        let taken = on_the_ground(&ctx);
        assert_eq!(taken.len(), stage + 1, "click {stage} did not yield exactly one cut");
        assert_eq!(*taken.last().unwrap(), cut, "click {stage} took the wrong thing");
        let cell = ctx.world.cached_block(at.0, at.1, at.2).unwrap();
        if stage + 1 < cuts.len() {
            assert_eq!(block_kind(cell), BLOCK_CARCASS_DEER, "the carcass vanished early");
            assert_eq!(butchering_stage(cell), stage + 1);
        } else {
            assert!(is_air(cell), "the last cut left something behind");
        }
    }
    // A click on the empty cell afterwards is nothing at all.
    use_block(&ctx, &handle, at);
    assert_eq!(on_the_ground(&ctx).len(), cuts.len());
    // ...and every cut wore the knife by one.
    let state = handle.state.lock().unwrap();
    let knife = state.inventory.slots()[0].expect("the knife is still there");
    assert_eq!(knife.damage, cuts.len() as u32);
}

/// A cut is thrown clear of the carcass towards whoever made it:
/// it starts above the lying body and comes down on the butcher's
/// side, a step away. One that appeared at the middle of the cell
/// sat inside the model and read as a rendering fault.
#[test]
fn a_cut_lands_at_the_butchers_feet_and_not_inside_the_carcass() {
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    // The hunter stands two cells south (+z) of the carcass, and
    // the cell between them is open ground: the fixture clears one
    // column only, and natural terrain is not.
    let at = (0, FLOOR + 1, 0);
    assert!(ctx.world.set_block(0, FLOOR, 1, BLOCK_STONE));
    for y in FLOOR + 1..FLOOR + 4 {
        assert!(ctx.world.set_block(0, y, 1, BLOCK_AIR));
    }
    assert!(ctx.world.set_block(at.0, at.1, at.2, carcass_at_stage(Species::Deer, 0)));
    use_block(&ctx, &handle, at);

    let mut items = ctx.items.lock().unwrap();
    let born = items.states();
    assert_eq!(born.len(), 1, "one cut");
    // Set down in the cell on the hunter's side, not in the carcass.
    assert!(
        (born[0].z - f64::from(at.2 as f32 + 1.5)).abs() < 1e-4 && (born[0].x - f64::from(at.0 as f32 + 0.5)).abs() < 1e-4,
        "the cut appeared at ({}, {}), not beside the carcass on the hunter's side",
        born[0].x,
        born[0].z
    );
    // ...and a moment later it lies on the floor there, not on the
    // carcass's slab.
    let now = Instant::now();
    for step in 0..30 {
        items.step(&ctx.world, 0.05, now + std::time::Duration::from_millis(50 * step));
    }
    let landed = items.states();
    assert!(
        landed[0].z > f64::from(at.2 as f32 + 1.0),
        "the cut ended up back on the carcass: z = {}",
        landed[0].z
    );
}

/// On a butcher's table the cuts go into the pack: a whole carcass worked
/// there used to leave a dozen scraps on the floor to be bent for one at a
/// time. A pack with no room still drops the cut rather than losing it.
#[test]
fn a_cut_on_the_butchers_table_goes_into_the_pack_and_falls_only_when_it_is_full() {
    use primitive_shared::types::{stack_limit, BLOCK_BUTCHER_TABLE};
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    let at = (0, FLOOR + 1, 0);
    assert!(ctx.world.set_block(at.0, FLOOR, at.2, BLOCK_BUTCHER_TABLE));
    assert!(ctx.world.set_block(at.0, at.1, at.2, carcass_at_stage(Species::Deer, 0)));

    use_block(&ctx, &handle, at);
    let first = Species::Deer.butchering()[0];
    assert!(on_the_ground(&ctx).is_empty(), "a cut on the table fell to the floor");
    assert_eq!(handle.state.lock().unwrap().inventory.count(first.0), first.1, "the cut is not in the pack");

    // Every slot but the knife full of stone: the next cut has nowhere to go.
    {
        let mut state = handle.state.lock().unwrap();
        for slot in 1..primitive_shared::inventory::SLOTS {
            state.inventory.take_from(slot, u32::MAX);
            state.inventory.put_in_slot(slot, Stack::new(BLOCK_STONE, stack_limit(BLOCK_STONE)));
        }
    }
    use_block(&ctx, &handle, at);
    let second = Species::Deer.butchering()[1];
    assert_eq!(on_the_ground(&ctx), vec![second], "a full pack lost the cut instead of dropping it");
}

#[test]
fn an_axe_ruins_the_skin_and_gets_the_rest() {
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_STONE_AXE, 1)));
    let at = (0, FLOOR + 1, 0);
    assert!(ctx.world.set_block(at.0, at.1, at.2, carcass_at_stage(Species::Deer, 0)));

    for _ in Species::Deer.butchering() {
        use_block(&ctx, &handle, at);
    }
    let taken = on_the_ground(&ctx);
    assert!(!taken.iter().any(|&(b, _)| b == BLOCK_HIDE), "the axe got the hide: {taken:?}");
    assert!(taken.iter().any(|&(b, _)| b == BLOCK_RAW_MEAT), "the axe got no meat: {taken:?}");
    assert_eq!(taken.len(), Species::Deer.butchering().len() - 1);
    assert!(is_air(ctx.world.cached_block(at.0, at.1, at.2).unwrap()));
}

#[test]
fn bare_hands_take_nothing_off_a_carcass_and_the_player_is_told_why() {
    let (ctx, handle, mut rx) = a_hunter();
    hold(&handle, None);
    let at = (0, FLOOR + 1, 0);
    let carcass = carcass_at_stage(Species::Deer, 0);
    assert!(ctx.world.set_block(at.0, at.1, at.2, carcass));

    use_block(&ctx, &handle, at);

    assert_eq!(ctx.world.cached_block(at.0, at.1, at.2), Some(carcass));
    assert!(on_the_ground(&ctx).is_empty());
    let said = errors(&mut rx);
    assert_eq!(said.len(), 1, "the player was told {said:?}");
    assert_eq!(said[0], "NeedsAKnife", "the hint does not name the tool: {said:?}");

    // A dead player cannot butcher either, whatever they hold.
    hold(&handle, Some(Stack::new(BLOCK_FLINT_KNIFE, 1)));
    let _ = handle.state.lock().unwrap().vitals.hurt(f32::MAX, "test");
    use_block(&ctx, &handle, at);
    assert_eq!(ctx.world.cached_block(at.0, at.1, at.2), Some(carcass));
}

#[test]
fn the_knife_that_breaks_on_a_cut_still_finishes_that_cut() {
    let (ctx, handle, _rx) = a_hunter();
    let total = tool_durability(BLOCK_FLINT_KNIFE).expect("a knife wears out");
    hold(&handle, Some(Stack::worn(BLOCK_FLINT_KNIFE, 1, total - 1)));
    let at = (0, FLOOR + 1, 0);
    assert!(ctx.world.set_block(at.0, at.1, at.2, carcass_at_stage(Species::Deer, 0)));

    use_block(&ctx, &handle, at);

    assert_eq!(on_the_ground(&ctx), vec![Species::Deer.butchering()[0]]);
    assert_eq!(
        butchering_stage(ctx.world.cached_block(at.0, at.1, at.2).unwrap()),
        1
    );
    let state = handle.state.lock().unwrap();
    assert!(state.inventory.block_in(0).is_none(), "the knife survived its last point");
}

#[test]
fn a_carcass_half_taken_apart_is_the_same_carcass_after_a_save_round_trip() {
    let (ctx, _handle, _rx) = a_hunter();
    let at = (0, FLOOR + 1, 0);
    let half = carcass_at_stage(Species::Deer, 2);
    assert!(ctx.world.set_block(at.0, at.1, at.2, half));

    let dir = std::env::temp_dir().join(format!(
        "primitive-carcass-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    ctx.world.save(&dir).expect("saved");
    let reopened = World::new(ctx.world.seed(), 8);
    reopened.load(&dir).expect("loaded");
    let chunk = reopened.generate(ChunkPos { x: 0, z: 0 });
    let _ = std::fs::remove_dir_all(&dir);

    let (_, lx, lz) = ChunkPos::from_global(at.0, at.2);
    let back = chunk.get(lx, at.1 as usize, lz);
    assert_eq!(back, half, "the stage was lost on the way through the file");
    assert_eq!(Species::of_carcass(back), Some(Species::Deer));
    assert_eq!(butchering_stage(back), 2);
}

#[test]
fn a_deer_that_dies_in_tall_grass_lies_on_the_meadow() {
    // A meadow is mostly tufts. A rule that wanted bare air under
    // every deer would put most kills back into the old heap.
    let column = |_x: i32, y: i32, _z: i32| {
        Some(match y {
            y if y <= FLOOR => BLOCK_STONE,
            y if y == FLOOR + 1 => BLOCK_TALL_GRASS,
            _ => BLOCK_AIR,
        })
    };
    assert_eq!(
        carcass_cell((0.5, FLOOR as f32 + 1.0, 0.5), column),
        Some((0, FLOOR + 1, 0))
    );
}

#[test]
fn a_deer_shot_in_the_shallows_lies_on_the_bed_and_one_in_deep_water_leaves_a_heap() {
    // The player watched a body turn into meat and guts the moment it
    // touched water, hide and bone and all: the shallows now hold it.
    let ford = |_x: i32, y: i32, _z: i32| {
        Some(match y {
            y if y <= FLOOR => BLOCK_STONE,
            y if y <= FLOOR + 2 => primitive_shared::types::BLOCK_WATER,
            _ => BLOCK_AIR,
        })
    };
    assert_eq!(carcass_cell((0.5, FLOOR as f32 + 1.0, 0.5), ford), Some((0, FLOOR + 1, 0)));
    // ...and the open sea does not: nothing to lie on within reach.
    let deep = |_x: i32, y: i32, _z: i32| {
        Some(if y > FLOOR + 40 { BLOCK_AIR } else { primitive_shared::types::BLOCK_WATER })
    };
    assert_eq!(carcass_cell((0.5, FLOOR as f32 + 20.0, 0.5), deep), None);
}

#[test]
fn an_animal_knocked_into_the_air_lands_on_the_ground_under_it() {
    let column = |_x: i32, y: i32, _z: i32| {
        Some(if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR })
    };
    // Two cells up in the middle of a hop: down to the floor.
    assert_eq!(
        carcass_cell((0.5, FLOOR as f32 + 3.0, 0.5), column),
        Some((0, FLOOR + 1, 0))
    );
    // Four cells up is out of the search, and the heap it is.
    assert_eq!(carcass_cell((0.5, FLOOR as f32 + 5.0, 0.5), column), None);
    // A cell nobody has loaded is not a cell a carcass can go in.
    assert_eq!(carcass_cell((0.5, FLOOR as f32 + 1.0, 0.5), |_, _, _| None), None);
}

#[test]
fn a_carcass_never_goes_on_a_torch() {
    // A placed thing is not free ground, and neither is the top of
    // a torch: it goes to the heap rather than putting a light out.
    let column = |_x: i32, y: i32, _z: i32| {
        Some(match y {
            y if y <= FLOOR => BLOCK_STONE,
            y if y == FLOOR + 1 => BLOCK_TORCH,
            _ => BLOCK_AIR,
        })
    };
    assert_eq!(carcass_cell((0.5, FLOOR as f32 + 1.0, 0.5), column), None);
}

#[test]
fn a_felled_tree_landing_on_an_animal_kills_it_as_it_kills_a_player() {
    // The bug: only players were asked, and a deer in the lane lived on
    // inside the logs written over it.
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    let (under, beside) = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        let under = animals.spawn(Species::Deer, (3.5, 20.0, 0.5)).expect("a deer");
        let beside = animals.spawn(Species::Deer, (3.5, 20.0, 4.5)).expect("another deer");
        (under, beside)
    };
    let laid: Vec<((i32, i32, i32), BlockId)> = (1..=5).map(|x| ((x, 20, 0), primitive_shared::types::BLOCK_LOG)).collect();
    crush_anyone_under(&ctx, &laid);
    let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(animals.health(under), None, "the deer under the trunk is still alive");
    assert!(animals.health(beside).is_some_and(|h| h > 0.0), "a deer four blocks off the lane was killed");
}
