use crate::acts::creatures::butchering_tests::{a_hunter, hold, FLOOR};
use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{BLOCK_BANDAGE, BLOCK_BREAD, BLOCK_CORPSE, BLOCK_IRON_INGOT};

/// The hunter of `a_hunter`, and a friend beside them, both in the
/// registry so `help_up` can find one from the other.
fn two_of_them() -> (Arc<Context>, Arc<players::PlayerHandle>, Arc<players::PlayerHandle>) {
    let (ctx, hunter, rx) = a_hunter();
    std::mem::forget(rx);
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    std::mem::forget(rx);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget(chunk_rx);
    let feet = (1.5, f64::from(FLOOR) + 1.0, 2.5);
    let friend = Arc::new(players::PlayerHandle::new(
        2,
        "friend".to_string(),
        "127.0.0.1:2".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        feet,
        crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, feet),
    ));
    assert!(ctx.registry.insert_unique(Arc::clone(&hunter)));
    assert!(ctx.registry.insert_unique(Arc::clone(&friend)));
    (ctx, hunter, friend)
}

fn down_by_a_wolf(handle: &Arc<players::PlayerHandle>) {
    let mut state = handle.state.lock().unwrap();
    let _ = state.vitals.hurt(survival::MAX_HEALTH, "was pulled down by a wolf");
    assert!(state.vitals.is_downed());
}

#[test]
fn a_friend_with_a_bandage_gets_a_bitten_player_up_and_it_is_the_friends_bandage_that_is_spent() {
    let (ctx, hunter, friend) = two_of_them();
    down_by_a_wolf(&hunter);
    hold(&friend, Some(Stack::new(BLOCK_BANDAGE, 2)));
    help_up(&ctx, &friend, hunter.id);
    assert_eq!(friend.state.lock().unwrap().inventory.count(BLOCK_BANDAGE), 1, "the friend's bandage was not spent");
    let outcome = hunter.state.lock().unwrap().vitals.step_downed(0.05);
    assert_eq!(outcome, survival::Outcome::Changed, "the bandage went on and the body stayed down");
    assert!(!hunter.state.lock().unwrap().vitals.is_downed());
}

#[test]
fn a_body_that_goes_down_on_a_seat_or_at_the_oars_is_off_it_by_the_next_tick() {
    // Every way off a seat, a bed, a horse or the oars is barred from the
    // ground, so a body left on one could neither crawl nor get up.
    let (ctx, hunter, _friend) = two_of_them();
    {
        let mut state = hunter.state.lock().unwrap();
        state.sitting_on = Some((1, FLOOR + 1, 1));
        state.rowing = Some(7);
    }
    down_by_a_wolf(&hunter);
    step_downed_body(&ctx, &hunter, 0.05);
    let state = hunter.state.lock().unwrap();
    assert!(state.vitals.is_downed(), "the tick did more than get the body off the seat");
    assert_eq!(state.sitting_on, None, "a downed body was left sitting where nothing lets it stand");
    assert_eq!(state.rowing, None, "a downed body was left pinned at the oars");
}

#[test]
fn a_friend_holding_the_wrong_thing_spends_nothing_and_raises_nobody() {
    let (ctx, hunter, friend) = two_of_them();
    down_by_a_wolf(&hunter);
    hold(&friend, Some(Stack::new(BLOCK_BREAD, 3)));
    help_up(&ctx, &friend, hunter.id);
    assert_eq!(friend.state.lock().unwrap().inventory.count(BLOCK_BREAD), 3, "bread was spent on a bite");
    assert_eq!(hunter.state.lock().unwrap().vitals.step_downed(0.05), survival::Outcome::Unchanged);
    // ...and nobody helps a body up with an empty hand.
    hold(&friend, None);
    help_up(&ctx, &friend, hunter.id);
    assert!(hunter.state.lock().unwrap().vitals.is_downed());
}

#[test]
fn a_player_saved_down_by_a_crash_joins_at_spawn_with_nothing_and_their_pack_where_they_lay() {
    // What the join does with `Restored::died_at`: the body goes where
    // the save says they lay, not where the joining player stands.
    let (ctx, hunter, _friend) = two_of_them();
    let mut profiles = crate::logic::profiles::Profiles::new();
    let first = profiles.restore("hunter", (0.5, 70.0, 0.5), survival::MAX_HEALTH);
    let mut pack = primitive_shared::inventory::Inventory::new();
    pack.put_in_slot(1, Stack::new(BLOCK_IRON_INGOT, 3));
    // The one column the fixture clears, so there is air to lie in.
    let lay_at = (0.5, f64::from(FLOOR) + 1.0, 0.5);
    profiles.store(first.uuid, pack, lay_at, 0.0, 0.0, 0.0, 20.0, 0, Default::default());
    let restored = profiles.restore("hunter", (0.5, 70.0, 0.5), survival::MAX_HEALTH);
    assert_eq!(restored.health, survival::MAX_HEALTH);
    {
        let mut state = hunter.state.lock().unwrap();
        state.inventory = restored.inventory;
        // Joined at the spawn, a long way from where they lay.
        state.position = (40.5, 70.0, 40.5);
    }

    leave_corpse_at(&ctx, &hunter, restored.died_at);

    let state = hunter.state.lock().unwrap();
    assert!(state.inventory.is_empty(), "the crash let the pack come back to life with its owner");
    let at = *state.bags.last().expect("no body was left for a death the crash interrupted");
    drop(state);
    assert!(
        at.0.abs() <= 1 && at.2.abs() <= 1,
        "the body was left at {at:?}, not where the save says they lay"
    );
    assert_eq!(ctx.world.cached_block(at.0, at.1, at.2).map(primitive_shared::types::block_kind), Some(BLOCK_CORPSE));
    assert_eq!(ctx.chests.lock().unwrap().contents(at).count(BLOCK_IRON_INGOT), 3);
}

#[test]
fn giving_up_on_the_ground_is_a_death_with_the_pack_in_a_corpse() {
    let (ctx, hunter, _friend) = two_of_them();
    hunter.state.lock().unwrap().inventory.put_in_slot(1, Stack::new(BLOCK_IRON_INGOT, 3));
    down_by_a_wolf(&hunter);
    give_up(&ctx, &hunter);
    let state = hunter.state.lock().unwrap();
    assert!(state.vitals.is_dead(), "giving up left the body alive");
    assert!(state.inventory.is_empty(), "the pack went on into the next life");
    let at = *state.bags.last().expect("no body was left");
    drop(state);
    assert_eq!(ctx.world.cached_block(at.0, at.1, at.2).map(primitive_shared::types::block_kind), Some(BLOCK_CORPSE));
    assert_eq!(ctx.chests.lock().unwrap().contents(at).count(BLOCK_IRON_INGOT), 3);
}
