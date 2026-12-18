//! **Two hands on one cell in the same instant.** Every gesture that pays a
//! player for changing a cell -- a break that drops the block, a slice that
//! drops a handful, a cleaver pulled out of a table -- read the cell, checked
//! it, and then wrote it. Two players doing that at once both read the same
//! block and both were paid for it. `World::replace_block` is the answer, and
//! these are the races, run the way two connections run them: two threads let
//! go together off one `Barrier`, a few hundred times.
//!
//! A race test that is green proves nothing unless the same test was red
//! without the fix; each of these was, at the rate its comment gives.

use crate::acts::creatures::butchering_tests::{a_hunter, FLOOR};
use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{BlockId, BLOCK_AIR, BLOCK_STONE};
use std::sync::Barrier;

/// On the floor, a stride from both players.
pub(super) const SPOT: (i32, i32, i32) = (0, FLOOR + 1, 1);

/// How many times each race is run. A few hundred is enough to see a window
/// a handful of instructions wide on a machine with two free cores.
pub(super) const RACES: usize = 300;

/// A second player in `ctx`, standing beside the first: a fresh handle every
/// race, so the anticheat's edit allowance is never what decides the result.
pub(super) fn a_player(id: u64, feet: (f64, f64, f64)) -> Arc<players::PlayerHandle> {
    let (tx, rx) = tokio::sync::mpsc::channel(1024);
    std::mem::forget(rx);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget(chunk_rx);
    Arc::new(players::PlayerHandle::new(
        id,
        format!("hand{id}"),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        feet,
        crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, feet),
    ))
}

/// The two players of one race, both within reach of `SPOT`.
pub(super) fn two_players(race: usize) -> (Arc<players::PlayerHandle>, Arc<players::PlayerHandle>) {
    let base = 100 + 2 * race as u64;
    (
        a_player(base, (0.5, f64::from(FLOOR) + 1.0, 2.5)),
        a_player(base + 1, (1.5, f64::from(FLOOR) + 1.0, 2.5)),
    )
}

/// Everything on the ground, counted: the number a dupe makes bigger.
pub(super) fn lying(ctx: &Arc<Context>) -> u32 {
    ctx.items.lock().unwrap().iter().map(|item| item.count).sum()
}

/// What a pack holds of `block`.
pub(super) fn carried(handle: &Arc<players::PlayerHandle>, block: BlockId) -> u32 {
    handle.state.lock().unwrap().inventory.count(block)
}

/// Runs `a` and `b` on two threads let go together, and waits for both.
///
/// Two gestures that race are rarely the same length before their write: a
/// break asks the anticheat, the rules, the tool and the ruin's seal first,
/// and a cleaver pulled asks almost nothing. Where one side is that short, the
/// test makes it over and over while the long one is under way, as a player
/// hammering a key does -- let go once each, the short one had written long
/// before the long one read, and the hole showed one race in a hundred.
pub(super) fn at_once(a: impl FnOnce() + Send, b: impl FnOnce() + Send) {
    let barrier = Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            barrier.wait();
            a();
        });
        scope.spawn(|| {
            barrier.wait();
            b();
        });
    });
}

/// The ground cleared and the cell set, before a race.
fn lay(ctx: &Arc<Context>, block: BlockId) {
    *ctx.items.lock().unwrap() = items::Items::new();
    assert!(ctx.world.set_block(SPOT.0, SPOT.1 - 1, SPOT.2, BLOCK_STONE));
    assert!(ctx.world.set_block(SPOT.0, SPOT.1, SPOT.2, block));
}

#[test]
fn two_players_breaking_one_chest_at_once_get_one_chest_between_them() {
    // Red before `replace_block`: both breaks read the chest, both wrote
    // air, both dropped a chest -- 212 races of 300.
    let block = primitive_shared::types::BLOCK_CHEST;
    let (ctx, _first, _rx) = a_hunter();
    // What one break gives, so the race is measured against the game's own
    // answer rather than a number written here.
    lay(&ctx, block);
    let (alone, _) = two_players(0);
    assert!(net::connection::set_block_from_client(&ctx, &alone, SPOT, BLOCK_AIR));
    let one = lying(&ctx);
    assert!(one > 0, "a chest broken by hand dropped nothing, so this race measures nothing");

    let mut doubled = 0;
    for race in 1..=RACES {
        lay(&ctx, block);
        let (a, b) = two_players(race);
        at_once(
            || {
                net::connection::set_block_from_client(&ctx, &a, SPOT, BLOCK_AIR);
            },
            || {
                net::connection::set_block_from_client(&ctx, &b, SPOT, BLOCK_AIR);
            },
        );
        if lying(&ctx) > one {
            doubled += 1;
        }
    }
    assert_eq!(doubled, 0, "{doubled} of {RACES} races broke one chest into two");
}

#[test]
fn two_players_slicing_one_block_at_once_get_one_handful_between_them() {
    // Red before `replace_block`: both slices read the whole block, both
    // wrote the same three quarters, both dropped a handful -- every race.
    use primitive_shared::dig;
    // A block a hand can slice and that gives a handful for the slice:
    // found rather than named, so a change to the dig table cannot leave this
    // testing a block that gives nothing.
    let face = (0i8, 1i8, 0i8);
    let side = dig::Side::from_normal((0, 1, 0)).unwrap();
    let block = (1..primitive_shared::types::KIND_MASK)
        .map(|id| id as BlockId)
        .find(|&id| {
            primitive_shared::types::is_breakable_with(id, None)
                && dig::next_bite_under(id, side, BLOCK_AIR).is_some()
                && primitive_shared::build::slice_handful(id).is_some()
                && primitive_shared::garden::mown(id).is_none()
        })
        .expect("no block a hand can slice for a handful");
    let (ctx, _first, _rx) = a_hunter();

    // How many slices took `block` to `now`: two slices one after the other
    // are two handfuls and a block two slices down, which is fair; two slices
    // that both read the whole block are two handfuls and a block one down.
    let slices_to = |now: BlockId| {
        let (mut at, mut n) = (block, 0u32);
        while at != now {
            match dig::next_bite_under(at, side, BLOCK_AIR) {
                Some(next) => {
                    at = next;
                    n += 1;
                }
                None => return u32::MAX,
            }
        }
        n
    };

    let mut doubled = 0;
    for race in 0..RACES {
        lay(&ctx, block);
        let (a, b) = two_players(race);
        at_once(
            || net::connection::dig_one_slice(&ctx, &a, SPOT, face),
            || net::connection::dig_one_slice(&ctx, &b, SPOT, face),
        );
        let now = ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2).unwrap();
        if lying(&ctx) > slices_to(now) {
            doubled += 1;
        }
    }
    assert_eq!(doubled, 0, "{doubled} of {RACES} races took one slice twice");
}

#[test]
fn a_cleaver_pulled_from_a_table_as_the_table_is_broken_never_leaves_two_tables() {
    // Red before `replace_block`: the pull read the table, the break wrote
    // air and dropped the table, and the pull then wrote a table back over
    // the air -- a table on the ground and one still standing. 129 races of
    // 300.
    use primitive_shared::butchery::with_cleaver;
    use primitive_shared::types::{BLOCK_BUTCHER_TABLE, BLOCK_BRONZE_CLEAVER};
    let (ctx, _first, _rx) = a_hunter();
    let table = with_cleaver(BLOCK_BUTCHER_TABLE, true);
    let tables = |ctx: &Arc<Context>, a: &Arc<players::PlayerHandle>, b: &Arc<players::PlayerHandle>| {
        let standing = ctx
            .world
            .cached_block(SPOT.0, SPOT.1, SPOT.2)
            .is_some_and(primitive_shared::butchery::is_table) as u32;
        let dropped: u32 = ctx
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|item| primitive_shared::butchery::is_table(item.block))
            .map(|item| item.count)
            .sum();
        standing + dropped + carried(a, BLOCK_BUTCHER_TABLE) + carried(b, BLOCK_BUTCHER_TABLE)
    };

    let mut doubled = 0;
    for race in 0..RACES {
        lay(&ctx, table);
        ctx.chests.lock().unwrap().take(SPOT);
        ctx.chests
            .lock()
            .unwrap()
            .edit(SPOT, |store| store.put_in_slot(0, Stack::new(BLOCK_BRONZE_CLEAVER, 1)));
        let (a, b) = two_players(race);
        // The cleaver's gesture is a few hundred nanoseconds from its read to
        // its write, so it is made over and over while the break is under
        // way -- pulled, driven back in, pulled -- as a player hammering the
        // key makes it. Each one is a read and a write of the table.
        let broken = std::sync::atomic::AtomicBool::new(false);
        at_once(
            || {
                net::connection::set_block_from_client(&ctx, &b, SPOT, BLOCK_AIR);
                broken.store(true, Ordering::Release);
            },
            || {
                while !broken.load(Ordering::Acquire) {
                    logic::butchery::cleaver_at_table(&ctx, &a, SPOT);
                }
                logic::butchery::cleaver_at_table(&ctx, &a, SPOT);
            },
        );
        if tables(&ctx, &a, &b) > 1 {
            doubled += 1;
        }
    }
    assert_eq!(doubled, 0, "{doubled} of {RACES} races made a second butcher's table");
}

#[test]
fn two_players_lifting_one_plant_at_once_get_one_plant_between_them() {
    // Red before `replace_block`: both lifts read the plant, both wrote air
    // and both put a plant in the pack -- 245 races of 300.
    use primitive_shared::garden;
    let plant = (1..primitive_shared::types::KIND_MASK)
        .map(|id| id as BlockId)
        .find(|&id| {
            garden::rooted(id).is_some()
                && garden::uproot_seconds(id, BLOCK_AIR, None).is_some()
                && primitive_shared::types::is_breakable_with(id, None)
        })
        .expect("no plant a hand can lift");
    let dug = garden::rooted(plant).unwrap();
    let (ctx, _first, _rx) = a_hunter();
    let long_ago = std::time::Instant::now() - std::time::Duration::from_secs(600);

    let mut doubled = 0;
    for race in 0..RACES {
        lay(&ctx, plant);
        let (a, b) = two_players(race);
        for hand in [&a, &b] {
            hand.state.lock().unwrap().uprooting = Some((SPOT, long_ago));
        }
        at_once(
            || logic::garden::uproot(&ctx, &a, SPOT, true),
            || logic::garden::uproot(&ctx, &b, SPOT, true),
        );
        if carried(&a, dug) + carried(&b, dug) + lying(&ctx) > 1 {
            doubled += 1;
        }
    }
    assert_eq!(doubled, 0, "{doubled} of {RACES} races lifted one plant twice");
}

#[test]
fn a_course_laid_on_a_wall_as_it_is_broken_never_stands_over_its_own_drop() {
    // Red before `replace_block`: the break dropped the course, and the
    // builder, who had read the course a moment before, wrote the wall a
    // course higher into the emptied cell -- 33 races of 300.
    use primitive_shared::build;
    let (held, first, second) = (1..primitive_shared::types::KIND_MASK)
        .map(|id| id as BlockId)
        .find_map(|held| {
            let first = build::lay(BLOCK_AIR, held, false, BLOCK_STONE, true).ok()?;
            let second = build::lay(first.result, held, false, BLOCK_STONE, true).ok()?;
            (!first.mortar && !second.mortar && primitive_shared::types::is_breakable_with(first.result, None))
                .then_some((held, first.result, second.result))
        })
        .expect("nothing a hand can lay two courses of");
    let (ctx, _first, _rx) = a_hunter();
    lay(&ctx, first);
    let (alone, _) = two_players(0);
    assert!(net::connection::set_block_from_client(&ctx, &alone, SPOT, BLOCK_AIR));
    assert!(lying(&ctx) > 0, "a course broken by hand dropped nothing, so this race measures nothing");

    let mut doubled = 0;
    for race in 1..=RACES {
        lay(&ctx, first);
        let (a, b) = two_players(race);
        {
            let mut state = b.state.lock().unwrap();
            state.selected_slot = 0;
            state.inventory.put_in_slot(0, Stack::new(held, 32));
        }
        // The builder lays until one course is down, and no more: a course
        // laid on the emptied cell is a fresh wall, paid for, and fair.
        let broken = std::sync::atomic::AtomicBool::new(false);
        at_once(
            || {
                net::connection::set_block_from_client(&ctx, &a, SPOT, BLOCK_AIR);
                broken.store(true, Ordering::Release);
            },
            || loop {
                let done = broken.load(Ordering::Acquire);
                net::connection::build_in_place(&ctx, &b, SPOT, true);
                if done || carried(&b, held) < 32 {
                    break;
                }
            },
        );
        // A second course standing in the cell was laid on the first, so the
        // first was never broken -- and a drop beside it is that first course
        // paid out as well.
        let now = ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2).unwrap();
        if now == second && lying(&ctx) > 0 {
            doubled += 1;
        }
    }
    assert_eq!(doubled, 0, "{doubled} of {RACES} races left a wall standing over its own drop");
}

#[test]
fn a_chest_broken_while_its_owner_is_moving_things_in_and_out_leaves_no_store_under_the_air() {
    // Red before the fix, every race: the move asked whether the chest
    // stood, the break spilled it and wrote air, and the move then made a
    // new store under nothing -- ingots out of the game, waiting for the next
    // chest set down on that cell.
    //
    // The window is the move's, a microsecond between its look and its
    // lock, against a break that spends tens of them between its write and
    // its spill: let go together it is hit by a descheduled thread or not at
    // all. So the mover is stopped in it (`interleave`) until the break is
    // done -- the order a scheduler finds one race in thousands, made every
    // time.
    use primitive_shared::protocol::Side;
    use primitive_shared::types::{BLOCK_CHEST, BLOCK_COPPER_INGOT};
    use std::sync::atomic::AtomicBool;
    let (ctx, _first, _rx) = a_hunter();
    let mut orphaned = 0;
    for race in 0..RACES / 10 {
        lay(&ctx, BLOCK_CHEST);
        ctx.chests.lock().unwrap().take(SPOT);
        let (a, b) = two_players(race);
        {
            let mut state = a.state.lock().unwrap();
            state.inventory.put_in_slot(0, Stack::new(BLOCK_COPPER_INGOT, 5));
            state.open_chest = Some(SPOT);
        }
        let (looked, broken) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        at_once(
            || {
                while !looked.load(Ordering::Acquire) {
                    std::hint::spin_loop();
                }
                net::connection::set_block_from_client(&ctx, &b, SPOT, BLOCK_AIR);
                broken.store(true, Ordering::Release);
            },
            || {
                let (looked, broken) = (Arc::clone(&looked), Arc::clone(&broken));
                interleave::on(move |point| {
                    if point == "chest_move: the chest was there" {
                        looked.store(true, Ordering::Release);
                        while !broken.load(Ordering::Acquire) {
                            std::hint::spin_loop();
                        }
                    }
                });
                let whole = primitive_shared::inventory::Portion::Whole;
                chest_move(&ctx, &a, (Side::Pack, 0), (Side::Chest, 0), whole);
                interleave::on(|_| {});
            },
        );
        let stored = ctx.chests.lock().unwrap().contents(SPOT).count(BLOCK_COPPER_INGOT);
        let air = ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2) == Some(BLOCK_AIR);
        if air && stored > 0 {
            orphaned += 1;
        }
        let all = stored
            + carried(&a, BLOCK_COPPER_INGOT)
            + ctx.items.lock().unwrap().iter().filter(|item| item.block == BLOCK_COPPER_INGOT).map(|item| item.count).sum::<u32>();
        assert_eq!(all, 5, "race {race}: five ingots went in and {all} came out");
    }
    assert_eq!(orphaned, 0, "{orphaned} of {} races left ingots in a store under the air", RACES / 10);
}

#[test]
fn a_chest_set_down_where_a_store_was_left_behind_spills_it_rather_than_holding_it() {
    use primitive_shared::types::{BLOCK_CHEST, BLOCK_COPPER_INGOT};
    let (ctx, _first, _rx) = a_hunter();
    lay(&ctx, BLOCK_AIR);
    ctx.chests.lock().unwrap().edit(SPOT, |store| store.add(BLOCK_COPPER_INGOT, 3));
    let (a, _) = two_players(0);
    {
        let mut state = a.state.lock().unwrap();
        state.selected_slot = 0;
        state.inventory.put_in_slot(0, Stack::new(BLOCK_CHEST, 1));
    }
    assert!(net::connection::set_block_from_client(&ctx, &a, SPOT, BLOCK_CHEST));
    assert_eq!(ctx.world.cached_block(SPOT.0, SPOT.1, SPOT.2).map(primitive_shared::types::block_kind), Some(BLOCK_CHEST));
    assert!(ctx.chests.lock().unwrap().contents(SPOT).is_empty(), "the new chest came holding what nobody put in it");
    let lying: u32 = ctx.items.lock().unwrap().iter().filter(|item| item.block == BLOCK_COPPER_INGOT).map(|item| item.count).sum();
    assert_eq!(lying, 3, "what was left in the store did not come out onto the ground");
}

/// Every one of `block` in the world of `ctx` and in `hands`: packs, every
/// container's store, and the ground.
fn everywhere(ctx: &Arc<Context>, hands: &[&Arc<players::PlayerHandle>], block: BlockId) -> u32 {
    let in_packs: u32 = hands.iter().map(|hand| carried(hand, block)).sum();
    let chests = ctx.chests.lock().unwrap();
    let in_stores: u32 = chests.positions().into_iter().map(|at| chests.contents(at).count(block)).sum();
    let on_ground: u32 = ctx.items.lock().unwrap().iter().filter(|item| item.block == block).map(|item| item.count).sum();
    in_packs + in_stores + on_ground
}

#[test]
fn a_death_while_the_saddlebags_come_off_never_leaves_the_pack_in_the_body_and_in_the_hand() {
    // Red before the fix: the unbuckle tried the load on a copy of the pack,
    // let the pack's lock go, and wrote the copy back -- and a death in
    // between had put the pack into the body, so the copy brought it back
    // to life beside it. The death is made in that gap (`interleave`).
    use primitive_shared::animals::Species;
    use primitive_shared::types::{BLOCK_COPPER_INGOT, BLOCK_COPPER_ORE};
    use std::sync::atomic::AtomicBool;
    let (ctx, rider, _rx) = a_hunter();
    let feet = rider.state.lock().unwrap().position;
    let horse = {
        let mut animals = ctx.animals.lock().unwrap();
        let horse = animals
            .spawn(Species::Horse, (feet.0 as f32, feet.1 as f32, feet.2 as f32 + 1.0))
            .expect("a horse");
        animals.keep_for_test(
            horse,
            primitive_shared::husbandry::Keeping { trust: 1.0, tame: true, ..primitive_shared::husbandry::Keeping::wild() },
        );
        let gear = animals.gear_for_test(horse).expect("gear");
        gear.saddle = true;
        let mut bags = primitive_shared::inventory::Inventory::new();
        bags.add(BLOCK_COPPER_ORE, 10);
        gear.bags = Some(bags);
        horse
    };
    rider.state.lock().unwrap().inventory.add(BLOCK_COPPER_INGOT, 7);

    let (unbuckling, died) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    at_once(
        || {
            while !unbuckling.load(Ordering::Acquire) {
                std::hint::spin_loop();
            }
            leave_corpse_at(&ctx, &rider, None);
            died.store(true, Ordering::Release);
        },
        || {
            let (unbuckling, died) = (Arc::clone(&unbuckling), Arc::clone(&died));
            interleave::on(move |point| {
                if point == "unbuckle: the bags are off the horse" {
                    unbuckling.store(true, Ordering::Release);
                    while !died.load(Ordering::Acquire) {
                        std::hint::spin_loop();
                    }
                }
            });
            logic::horses::unbuckle(&ctx, &rider, horse);
            interleave::on(|_| {});
        },
    );
    let ingots = everywhere(&ctx, &[&rider], BLOCK_COPPER_INGOT);
    assert_eq!(ingots, 7, "seven ingots in the pack at the death, and {ingots} after it");
    let ore = everywhere(&ctx, &[&rider], BLOCK_COPPER_ORE);
    let on_horse: u32 = ctx
        .animals
        .lock()
        .unwrap()
        .gear_for_test(horse)
        .and_then(|gear| gear.bags.as_ref().map(|bags| bags.count(BLOCK_COPPER_ORE)))
        .unwrap_or(0);
    assert_eq!(ore + on_horse, 10, "ten ore in the bags, and {} after", ore + on_horse);
}

#[test]
fn a_dead_player_takes_nothing_out_of_saddlebags_left_open() {
    // Red before the fix: every chest gesture asked whether the hand was a
    // dead one, and the saddlebags did not.
    use primitive_shared::animals::Species;
    use primitive_shared::protocol::Side;
    use primitive_shared::types::BLOCK_COPPER_ORE;
    let (ctx, rider, _rx) = a_hunter();
    let feet = rider.state.lock().unwrap().position;
    let horse = {
        let mut animals = ctx.animals.lock().unwrap();
        let horse = animals
            .spawn(Species::Horse, (feet.0 as f32, feet.1 as f32, feet.2 as f32 + 1.0))
            .expect("a horse");
        let gear = animals.gear_for_test(horse).expect("gear");
        gear.saddle = true;
        let mut bags = primitive_shared::inventory::Inventory::new();
        bags.add(BLOCK_COPPER_ORE, 10);
        gear.bags = Some(bags);
        horse
    };
    logic::horses::open_bags(&ctx, &rider, horse);
    assert_eq!(rider.state.lock().unwrap().open_bags, Some(horse), "the bags did not open, so this measures nothing");
    {
        let mut state = rider.state.lock().unwrap();
        for _ in 0..20 {
            if state.vitals.is_dead() {
                break;
            }
            state.vitals.hurt(1000.0, "a test");
        }
        assert!(state.vitals.is_dead(), "the rider would not die");
    }
    chest_move(&ctx, &rider, (Side::Chest, 0), (Side::Pack, 0), primitive_shared::inventory::Portion::Whole);
    assert_eq!(carried(&rider, BLOCK_COPPER_ORE), 0, "a dead hand took ore out of the saddlebags");
}

#[test]
fn a_reaper_gathers_only_the_harvest_and_not_a_stone_thrown_elsewhere_in_the_same_instant() {
    // Red before the fix: the reaper's hand took everything spawned since a
    // mark, wherever it lay -- and a stone thrown by somebody else in that
    // instant went into the reaper's pack. The throw is made in the gap
    // (`interleave`).
    use primitive_shared::types::BLOCK_FLINT;
    use std::sync::atomic::AtomicBool;
    let crop = (1..primitive_shared::types::KIND_MASK)
        .map(|id| id as BlockId)
        .find(|&id| {
            reaped_into_the_pack(id)
                && primitive_shared::types::is_breakable_with(id, None)
                && primitive_shared::types::block_drop(id).is_some_and(|drop| drop != BLOCK_FLINT)
        })
        .expect("no crop a hand can reap");
    let (ctx, _first, _rx) = a_hunter();
    lay(&ctx, crop);
    let (reaper, thrower) = two_players(0);
    {
        let mut state = thrower.state.lock().unwrap();
        state.selected_slot = 0;
        state.inventory.put_in_slot(0, Stack::new(BLOCK_FLINT, 1));
    }
    let (reaped, thrown) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    at_once(
        || {
            while !reaped.load(Ordering::Acquire) {
                std::hint::spin_loop();
            }
            drop_from_slot(&ctx, &thrower, 0, false);
            thrown.store(true, Ordering::Release);
        },
        || {
            let (reaped, thrown) = (Arc::clone(&reaped), Arc::clone(&thrown));
            interleave::on(move |point| {
                if point == "break: the drop is down" {
                    reaped.store(true, Ordering::Release);
                    while !thrown.load(Ordering::Acquire) {
                        std::hint::spin_loop();
                    }
                }
            });
            net::connection::set_block_from_client(&ctx, &reaper, SPOT, BLOCK_AIR);
            interleave::on(|_| {});
        },
    );
    assert!(carried(&reaper, primitive_shared::types::block_drop(crop).unwrap()) > 0, "the reaper gathered no harvest");
    assert_eq!(carried(&reaper, BLOCK_FLINT), 0, "the reaper's pack took a stone somebody else threw");
}

#[test]
fn a_log_moved_out_of_the_hand_as_it_is_piled_is_not_both_piled_and_kept() {
    // Red before the fix: the pile was laid on the hand as it was read, and
    // the square paid after with the take's answer thrown away -- a log
    // moved to another square in between (another message) was piled and
    // still in the pack.
    let log = (1..primitive_shared::types::KIND_MASK)
        .map(|id| id as BlockId)
        .find(|&id| primitive_shared::pit::is_log(id))
        .expect("no log");
    let (ctx, piler, _rx) = a_hunter();
    lay(&ctx, BLOCK_AIR);
    {
        let mut state = piler.state.lock().unwrap();
        state.selected_slot = 0;
        state.inventory.put_in_slot(0, Stack::new(log, 1));
    }
    let hand = Arc::clone(&piler);
    interleave::on(move |point| {
        if point == "pile_log: the hand was read" {
            let mut state = hand.state.lock().unwrap();
            let moved = state.inventory.take_slot(0).expect("the log");
            state.inventory.put_in_slot(5, moved);
        }
    });
    pile_log(&ctx, &piler, SPOT);
    interleave::on(|_| {});
    let piled = ctx
        .world
        .cached_block(SPOT.0, SPOT.1, SPOT.2)
        .is_some_and(primitive_shared::pit::is_log_pile) as u32;
    let kept = carried(&piler, log);
    assert_eq!(piled + kept, 1, "one log, and {piled} piled with {kept} still in the pack");
}

// ---- the ground's cap ----

/// `players` players each throwing `each` stones, one a throw, the way the
/// drop key throws them.
fn throw_stones(ctx: &Arc<Context>, players: usize, each: u32) -> Vec<Arc<players::PlayerHandle>> {
    use primitive_shared::types::BLOCK_FLINT;
    (0..players)
        .map(|n| {
            let hand = a_player(5000 + n as u64, (0.5, f64::from(FLOOR) + 1.0, 2.5));
            hand.state.lock().unwrap().selected_slot = 0;
            hand.state.lock().unwrap().inventory.add(BLOCK_FLINT, each);
            for _ in 0..each {
                // The square thrown from refilled from the rest of the pack,
                // as a player reaching in would.
                {
                    let mut state = hand.state.lock().unwrap();
                    if state.inventory.count_in(0) == 0 && state.inventory.take_exact(BLOCK_FLINT, 1) {
                        state.inventory.put_in_slot(0, Stack::new(BLOCK_FLINT, 1));
                    }
                }
                drop_from_slot(ctx, &hand, 0, false);
            }
            hand
        })
        .collect()
}

#[test]
fn a_chest_broken_on_ground_full_of_thrown_stones_spills_everything_it_held() {
    // Red before the fix: twenty players threw stones until the world's cap
    // refused them, and the chest broken after spilled nothing at all.
    use primitive_shared::types::{BLOCK_CHEST, BLOCK_COPPER_INGOT};
    let (ctx, _first, _rx) = a_hunter();
    let _hands = throw_stones(&ctx, 20, 200);
    assert!(lying(&ctx) as usize >= items::MAX_ITEMS / 2, "the ground was not filled, so this measures nothing");
    assert!(ctx.world.set_block(SPOT.0, SPOT.1, SPOT.2, BLOCK_CHEST));
    ctx.chests.lock().unwrap().edit(SPOT, |chest| chest.add(BLOCK_COPPER_INGOT, 27));
    spill_chest(&ctx, SPOT);
    let ingots: u32 = ctx
        .items
        .lock()
        .unwrap()
        .iter()
        .filter(|item| item.block == BLOCK_COPPER_INGOT)
        .map(|item| item.count)
        .sum();
    assert_eq!(ingots, 27, "a chest broken on a full ground spilled {ingots} of its 27 ingots");
}

#[test]
fn one_player_throwing_without_end_still_leaves_another_room_to_throw_and_keeps_what_was_refused() {
    // Red before the fix: one player alone filled the whole of the world's
    // cap with thrown stones, and nobody else could put anything down.
    use primitive_shared::types::BLOCK_FLINT;
    let (ctx, _first, _rx) = a_hunter();
    let flooder = throw_stones(&ctx, 1, 2500).remove(0);
    let flooded = lying(&ctx);
    // ...what the world refused is still in the pack, not gone.
    assert_eq!(flooded + carried(&flooder, BLOCK_FLINT), 2500, "a refused throw lost its stone");
    let other = a_player(9000, (0.5, f64::from(FLOOR) + 1.0, 2.5));
    other.state.lock().unwrap().selected_slot = 0;
    other.state.lock().unwrap().inventory.put_in_slot(0, Stack::new(BLOCK_FLINT, 1));
    drop_from_slot(&ctx, &other, 0, false);
    assert_eq!(carried(&other, BLOCK_FLINT), 0, "with {flooded} of one player's stones down, another's throw was refused");
}
