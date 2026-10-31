use super::*;
use primitive_shared::inventory::{
    filled_jug, jug_contents, Stack, JUG_UNITS, MAX_STACK, SLOTS,
};
use primitive_shared::types::{BLOCK_GRAIN, BLOCK_JUG, BLOCK_RAW_MEAT, BLOCK_HANDFUL_SAND, BLOCK_STONE};

fn a_player_with_a_pack() -> Arc<players::PlayerHandle> {
    let (tx, rx) = tokio::sync::mpsc::channel(64);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    // Kept alive: a dropped receiver closes the queue and every
    // `send` below would count as a drop.
    std::mem::forget((rx, chunk_rx));
    Arc::new(players::PlayerHandle::new(
        1,
        "potter".to_string(),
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
    ))
}

#[test]
fn pouring_a_jug_out_gives_back_exactly_what_went_into_it() {
    let handle = a_player_with_a_pack();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(0, Stack::new(BLOCK_JUG, 1));
        assert_eq!(state.inventory.add(BLOCK_GRAIN, 9), 0);
    }

    pour_into_jug(&handle, 1, 0);
    {
        let state = handle.state.lock().unwrap();
        assert_eq!(
            jug_contents(&state.inventory.slots()[0].unwrap()),
            Some((BLOCK_GRAIN, 9))
        );
        assert_eq!(
            state.inventory.count(BLOCK_GRAIN),
            0,
            "the grain was in the pack and in the jug at once"
        );
    }

    empty_jug(&handle, 0);
    let state = handle.state.lock().unwrap();
    assert_eq!(state.inventory.count(BLOCK_GRAIN), 9);
    assert_eq!(state.inventory.count(BLOCK_JUG), 1, "the jug went with it");
    assert_eq!(
        jug_contents(&state.inventory.slots()[0].unwrap()),
        None,
        "the jug kept a copy"
    );
}

#[test]
fn a_jug_takes_what_it_can_hold_and_leaves_the_rest_in_the_pack() {
    let handle = a_player_with_a_pack();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(0, Stack::new(BLOCK_JUG, 1));
        assert_eq!(state.inventory.add(BLOCK_HANDFUL_SAND, JUG_UNITS + 7), 0);
    }

    pour_into_jug(&handle, 1, 0);

    let state = handle.state.lock().unwrap();
    assert_eq!(
        jug_contents(&state.inventory.slots()[0].unwrap()),
        Some((BLOCK_HANDFUL_SAND, JUG_UNITS))
    );
    assert_eq!(
        state.inventory.count(BLOCK_HANDFUL_SAND),
        7,
        "the overflow was poured into the floor"
    );
}

#[test]
fn a_jug_refuses_what_would_stop_rotting_inside_it() {
    // The server asks `types::pours` again rather than trusting the
    // screen that offered the gesture -- and a client that skipped
    // the question would otherwise have a larder that stops time.
    let handle = a_player_with_a_pack();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(0, Stack::new(BLOCK_JUG, 1));
        assert_eq!(state.inventory.add(BLOCK_RAW_MEAT, 4), 0);
    }

    pour_into_jug(&handle, 1, 0);

    let state = handle.state.lock().unwrap();
    assert_eq!(jug_contents(&state.inventory.slots()[0].unwrap()), None);
    assert_eq!(state.inventory.count(BLOCK_RAW_MEAT), 4);
}

#[test]
fn a_jug_of_grain_will_not_swallow_a_handful_of_sand() {
    // One number describes one kind of contents. Replacing them is
    // deleting them, so the pour is refused outright.
    let handle = a_player_with_a_pack();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(0, filled_jug(BLOCK_GRAIN, 3));
        assert_eq!(state.inventory.add(BLOCK_HANDFUL_SAND, 5), 0);
    }

    pour_into_jug(&handle, 1, 0);

    let state = handle.state.lock().unwrap();
    assert_eq!(
        jug_contents(&state.inventory.slots()[0].unwrap()),
        Some((BLOCK_GRAIN, 3))
    );
    assert_eq!(state.inventory.count(BLOCK_HANDFUL_SAND), 5);
}

#[test]
fn tipping_a_jug_into_a_pack_with_no_room_keeps_the_goods_in_the_jug() {
    // Every slot but the jug's own is full of something else, so
    // there is nowhere for the grain to land. It stays where it is
    // rather than falling out of the world.
    let handle = a_player_with_a_pack();
    {
        let mut state = handle.state.lock().unwrap();
        state.inventory.put_in_slot(0, filled_jug(BLOCK_GRAIN, 6));
        for slot in 1..SLOTS {
            state
                .inventory
                .put_in_slot(slot, Stack::new(BLOCK_STONE, MAX_STACK));
        }
    }

    empty_jug(&handle, 0);

    let state = handle.state.lock().unwrap();
    assert_eq!(
        jug_contents(&state.inventory.slots()[0].unwrap()),
        Some((BLOCK_GRAIN, 6)),
        "the grain was tipped into nowhere"
    );
}
