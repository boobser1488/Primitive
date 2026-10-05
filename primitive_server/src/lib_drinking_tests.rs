use super::*;
use primitive_shared::inventory::{MAX_STACK, SLOTS};
use primitive_shared::types::{BLOCK_JUG, BLOCK_JUG_WATER, BLOCK_STONE};

fn a_thirsty_player() -> (Arc<Context>, Arc<players::PlayerHandle>) {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    // Kept alive: a dropped receiver closes the queue, and `send`
    // would then count every message as dropped rather than sent.
    std::mem::forget((rx, chunk_rx));
    let handle = Arc::new(players::PlayerHandle::new(
        1,
        "thirsty".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        (0.5, 20.0, 0.5),
        crate::logic::anticheat::AntiCheat::new(
            crate::settings::AntiCheatSettings::default(),
            8,
            (0.5, 20.0, 0.5),
        ),
    ));
    {
        let mut state = handle.state.lock().unwrap();
        state.vitals.set_hydration(0.0);
    }
    (ctx, handle)
}

#[test]
fn a_jug_with_nowhere_to_put_the_empty_one_is_not_drunk_for_free() {
    // The pack is full to the last slot and the first one holds two
    // full jugs, so the empty jug a drink produces has nowhere to
    // go. The gesture has to refuse *before* the water is credited:
    // crediting it first and then bailing out is an unlimited
    // drinking fountain, because the full jug is still there to be
    // clicked again.
    let (ctx, handle) = a_thirsty_player();
    {
        let mut state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.add(BLOCK_JUG_WATER, 2), 0);
        for _ in 1..SLOTS {
            assert_eq!(state.inventory.add(BLOCK_STONE, MAX_STACK), 0);
        }
        assert!(
            !state.inventory.has_room_for(BLOCK_JUG, 1),
            "the pack still has room, so this test proves nothing"
        );
    }

    eat_from_slot(&ctx, &handle, 0);

    let state = handle.state.lock().unwrap();
    assert_eq!(
        state.inventory.count(BLOCK_JUG_WATER),
        2,
        "the jug was spent after all"
    );
    assert!(
        state.vitals.hydration_fraction() < 0.01,
        "the water was credited without the jug being emptied"
    );
}

#[test]
fn a_jug_that_does_fit_is_drunk_and_comes_back_empty() {
    // The other half, so the guard above cannot be satisfied by
    // refusing everything.
    let (ctx, handle) = a_thirsty_player();
    {
        let mut state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.add(BLOCK_JUG_WATER, 2), 0);
    }

    eat_from_slot(&ctx, &handle, 0);

    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count(BLOCK_JUG_WATER), 1);
    assert_eq!(state.inventory.count(BLOCK_JUG), 1);
    assert!(state.vitals.hydration_fraction() > 0.4, "the drink did nothing");
}

/// **The pack pays for what the animal decided**: one grain for a feed,
/// wool for the knife's wear, a bowl for a bowl of milk -- and nothing at
/// all for a feed refused.
#[test]
fn tending_a_sheep_spends_the_feed_and_pays_out_the_wool_and_the_milk() {
    use primitive_shared::husbandry::Keeping;
    use primitive_shared::types::{BLOCK_BOWL, BLOCK_BOWL_MILK, BLOCK_FLINT_KNIFE, BLOCK_GRAIN, BLOCK_WOOL};
    let (ctx, handle) = a_thirsty_player();
    let ewe = ctx.animals.lock().unwrap().spawn_at(primitive_shared::animals::Species::Sheep, (1.5, 20.0, 0.5)).unwrap();
    let hold = |block, count| {
        let mut state = handle.state.lock().unwrap();
        state.inventory = primitive_shared::inventory::Inventory::new();
        assert_eq!(state.inventory.add(block, count), 0);
        state.selected_slot = 0;
    };
    hold(BLOCK_GRAIN, 3);
    tend_animal(&ctx, &handle, ewe);
    tend_animal(&ctx, &handle, ewe);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_GRAIN), 2, "a refused feed was spent, or a taken one was not");

    let tame = Keeping { trust: 1.0, tame: true, home: Some((1.5, 20.0, 0.5)), ..Keeping::wild() };
    ctx.animals.lock().unwrap().keep_for_test(ewe, tame);
    hold(BLOCK_FLINT_KNIFE, 1);
    tend_animal(&ctx, &handle, ewe);
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_WOOL), primitive_shared::husbandry::FLEECE_WOOL);

    let _lamb = ctx.animals.lock().unwrap().bear_young(ewe).expect("a lamb");
    hold(BLOCK_BOWL, 2);
    tend_animal(&ctx, &handle, ewe);
    let state = handle.state.lock().unwrap();
    assert_eq!((state.inventory.count(BLOCK_BOWL), state.inventory.count(BLOCK_BOWL_MILK)), (1, 1));
}

#[test]
fn a_stew_is_eaten_and_its_bowl_comes_back_to_the_pack() {
    use primitive_shared::types::{BLOCK_BOWL, BLOCK_STEW};
    let (ctx, handle) = a_thirsty_player();
    {
        let mut state = handle.state.lock().unwrap();
        state.vitals.set_nourishment(0.0);
        assert_eq!(state.inventory.add(BLOCK_STEW, 2), 0);
    }
    assert!(eat_from_slot(&ctx, &handle, 0), "a hungry player could not eat a stew");
    {
        let state = handle.state.lock().unwrap();
        assert_eq!(state.inventory.count(BLOCK_STEW), 1);
        assert_eq!(state.inventory.count(BLOCK_BOWL), 1, "the bowl was eaten with the stew");
    }
    // The last one leaves its own slot for its bowl, however full the
    // pack is.
    {
        let mut state = handle.state.lock().unwrap();
        for _ in 0..SLOTS {
            let _ = state.inventory.add(BLOCK_STONE, MAX_STACK);
        }
    }
    assert!(eat_from_slot(&ctx, &handle, 0), "the last bowl of stew in a full pack was refused");
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count(BLOCK_STEW), 0);
    assert_eq!(state.inventory.count(BLOCK_BOWL), 2, "a bowl went missing");
}

#[test]
fn a_stew_with_nowhere_to_put_its_bowl_is_not_eaten() {
    use primitive_shared::types::{BLOCK_BOWL, BLOCK_STEW};
    let (ctx, handle) = a_thirsty_player();
    {
        let mut state = handle.state.lock().unwrap();
        state.vitals.set_nourishment(0.0);
        assert_eq!(state.inventory.add(BLOCK_STEW, 2), 0);
        for _ in 1..SLOTS {
            assert_eq!(state.inventory.add(BLOCK_STONE, MAX_STACK), 0);
        }
        assert!(!state.inventory.has_room_for(BLOCK_BOWL, 1), "the pack has room, so this proves nothing");
    }
    assert!(!eat_from_slot(&ctx, &handle, 0), "a stew was eaten with nowhere for its bowl");
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count(BLOCK_STEW), 2);
    assert!(state.vitals.nourishment_fraction() < 0.01, "the stew was credited and not spent");
}
