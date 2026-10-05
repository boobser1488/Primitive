use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{tool_durability, BLOCK_STONE_PICKAXE};

#[test]
fn throwing_a_worn_tool_on_the_ground_does_not_repair_it() {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget((rx, chunk_rx));
    let feet = (0.5, 20.0, 0.5);
    let handle = Arc::new(players::PlayerHandle::new(
        1,
        "butterfingers".to_string(),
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
    let total = tool_durability(BLOCK_STONE_PICKAXE).expect("a pick wears out");
    let half = total / 2;
    {
        let mut state = handle.state.lock().unwrap();
        state
            .inventory
            .put_in_slot(0, Stack::worn(BLOCK_STONE_PICKAXE, 1, half));
    }

    drop_from_slot(&ctx, &handle, 0, true);

    // ...and picked back up, through exactly the closure the tick loop
    // uses -- by a thrower who stepped away from it and came back, the
    // way a throw is given back (`items::RECLAIM_AFTER`).
    let later = Instant::now() + std::time::Duration::from_secs(5);
    {
        let mut items = ctx.items.lock().unwrap();
        let mut state = handle.state.lock().unwrap();
        items.collect_near(handle.id, (feet.0 + 3.0, feet.1, feet.2), later, |_, _, _| 0);
        items.collect_near(handle.id, feet, later, |block, count, damage| {
            let left = state.inventory.add_worn(block, count, damage);
            count - left
        });
    }

    let state = handle.state.lock().unwrap();
    let back = state
        .inventory
        .slots()
        .iter()
        .flatten()
        .find(|stack| stack.block == BLOCK_STONE_PICKAXE)
        .copied()
        .expect("the pick was not picked back up");
    assert_eq!(back.damage, half, "the ground repaired the pick");
}

#[test]
fn a_worn_tool_thrown_into_a_world_with_no_room_for_items_comes_back_as_worn_as_it_left() {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget((rx, chunk_rx));
    let feet = (0.5, 20.0, 0.5);
    let handle = Arc::new(players::PlayerHandle::new(
        1,
        "hoarder".to_string(),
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
    // The world is at its item cap: every throw from here is refused
    // and the stack has to go back into the pack.
    {
        let mut items = ctx.items.lock().unwrap();
        let now = Instant::now();
        for _ in 0..crate::items::MAX_ITEMS {
            items.spawn_worn(
                primitive_shared::types::BLOCK_STONE,
                1,
                0,
                (100.5, 20.0, 100.5),
                (0.0, 0.0, 0.0),
                None,
                now,
            );
        }
    }
    let total = tool_durability(BLOCK_STONE_PICKAXE).expect("a pick wears out");
    let half = total / 2;
    {
        let mut state = handle.state.lock().unwrap();
        state
            .inventory
            .put_in_slot(0, Stack::worn(BLOCK_STONE_PICKAXE, 1, half));
    }

    assert!(!drop_from_slot(&ctx, &handle, 0, true), "a throw into a full world was accepted");

    let state = handle.state.lock().unwrap();
    let back = state
        .inventory
        .slots()
        .iter()
        .flatten()
        .find(|stack| stack.block == BLOCK_STONE_PICKAXE)
        .copied()
        .expect("the refused throw deleted the pick");
    assert_eq!(back.damage, half, "a refused throw repaired the pick");
}

#[cfg(feature = "mods")]
#[test]
fn a_mod_healing_a_dead_player_does_not_raise_them_where_they_fell() {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget((rx, chunk_rx));
    let feet = (0.5, 20.0, 0.5);
    let handle = Arc::new(players::PlayerHandle::new(
        1,
        "fallen".to_string(),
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
    {
        let mut state = handle.state.lock().unwrap();
        assert!(matches!(
            state.vitals.hurt(f32::MAX, "a test"),
            survival::Outcome::Died { .. }
        ));
    }

    // A regeneration aura, say, that heals everybody every tick.
    let outcome = heal_player(&ctx, &handle, 5.0);

    let state = handle.state.lock().unwrap();
    assert!(state.vitals.is_dead(), "a heal raised a corpse without a respawn");
    assert_eq!(state.vitals.health(), 0.0, "a corpse was given health");
    assert_eq!(outcome, survival::Outcome::Unchanged);
}
