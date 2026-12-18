use super::*;
use crate::logic::plugins::tests::host_with;

fn view() -> HostView {
    HostView {
        time_of_day: 0.5,
        seed: 4242,
        tick: 99,
        players: vec![(7, "Shamkhan".to_string(), (1.0, 2.0, 3.0))],
        blocks: HashMap::new(),
        ..HostView::default()
    }
}

#[test]
fn a_plugin_can_move_a_player() {
    // The canonical plugin -- /home, /spawn, /warp -- was impossible
    // before this: a script could talk to a player but not move one.
    let (mut host, _dir) = host_with("fn on_tick(t) { teleport(7, 10.0, 40.0, -5.0); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    match effects.first() {
        Some(Effect::Teleport { player, x, y, z }) => {
            assert_eq!(*player, 7);
            assert_eq!((*x, *y, *z), (10.0, 40.0, -5.0));
        }
        other => panic!("expected a teleport, got {other:?}"),
    }
}

#[test]
fn fill_writes_a_whole_box_in_one_call() {
    // A loop of set_block in the script hits the engine's operation
    // limit long before it has built a wall.
    let (mut host, _dir) =
        host_with("fn on_tick(t) { fill(0, 10, 0, 2, 10, 2, block_id(\"stone\")); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    assert_eq!(effects.len(), 9, "3x1x3 should be nine blocks");
    assert!(effects.iter().all(|e| matches!(e, Effect::SetBlock { .. })));
}

#[test]
fn fill_is_bounded_so_a_script_cannot_stall_the_tick_loop() {
    // The tick loop is where every player's snapshot comes from.
    let (mut host, _dir) =
        host_with("fn on_tick(t) { fill(0, 0, 0, 999, 63, 999, 3); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    assert_eq!(effects.len(), MAX_FILL_BLOCKS);
}

#[test]
fn fill_reports_how_much_it_actually_did() {
    // So a script can notice it was truncated rather than assume the
    // wall is there.
    let (mut host, _dir) = host_with(
        "fn on_tick(t) { let n = fill(0, 0, 0, 999, 63, 999, 3); log(\"\" + n); }",
    );
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    let logged = effects.iter().find_map(|e| match e {
        Effect::Log { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(logged.as_deref(), Some(MAX_FILL_BLOCKS.to_string().as_str()));
}

#[test]
fn fill_stays_inside_the_world_vertically() {
    let (mut host, _dir) =
        host_with("fn on_tick(t) { fill(0, -50, 0, 0, 500, 0, 3); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    // The world's own height, not the number it used to be: a fill
    // from -50 to 500 is clamped to the column, and the column was
    // sixty-four tall when this was written and is `CHUNK_SIZE_Y` now.
    let height = primitive_shared::types::CHUNK_SIZE_Y as i32;
    for effect in &effects {
        if let Effect::SetBlock { y, .. } = effect {
            assert!((0..height).contains(y), "wrote outside the world at y={y}");
        }
    }
    assert_eq!(effects.len(), height as usize);
}

#[test]
fn fill_refuses_a_block_that_does_not_exist() {
    let (mut host, _dir) = host_with("fn on_tick(t) { fill(0, 0, 0, 4, 0, 4, 9999); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    assert!(effects.is_empty(), "an unknown block reached the world");
}

#[test]
fn a_plugin_can_drop_a_block() {
    let (mut host, _dir) =
        host_with("fn on_tick(t) { spawn_falling_block(1, 50, 2, block_id(\"sand\")); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    assert!(matches!(
        effects.first(),
        Some(Effect::SpawnFallingBlock { .. })
    ));
}

#[test]
fn names_and_ids_round_trip() {
    // So scripts can say what they mean instead of carrying a table
    // of magic numbers that changes whenever a block is added.
    let (mut host, _dir) = host_with(
        "fn on_tick(t) { log(block_name(block_id(\"cobblestone\"))); }",
    );
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    let logged = effects.iter().find_map(|e| match e {
        Effect::Log { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(logged.as_deref(), Some("cobblestone"));
}

#[test]
fn an_unknown_block_name_is_minus_one_rather_than_a_valid_block() {
    let (mut host, _dir) =
        // Not "cheese" any more: the game makes cheese now
        // (`types::BLOCK_CHEESE`), and the unknown name has to stay
        // unknown.
        host_with("fn on_tick(t) { log(\"\" + block_id(\"moon_cheese\")); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    let logged = effects.iter().find_map(|e| match e {
        Effect::Log { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(logged.as_deref(), Some("-1"));
}

#[test]
fn a_plugin_can_look_a_player_up_by_name() {
    let (mut host, _dir) =
        host_with("fn on_tick(t) { log(\"\" + player_id(\"shamkhan\")); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    let logged = effects.iter().find_map(|e| match e {
        Effect::Log { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(logged.as_deref(), Some("7"), "name lookup should be case-insensitive");
}

#[test]
fn an_absent_player_is_minus_one_not_zero() {
    // 0 is not a valid id, but a script that forgets to check would
    // silently address player 0 rather than nobody.
    let (mut host, _dir) =
        host_with("fn on_tick(t) { log(\"\" + player_id(\"nobody\")); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    let logged = effects.iter().find_map(|e| match e {
        Effect::Log { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(logged.as_deref(), Some("-1"));
}

#[test]
fn the_world_seed_and_tick_are_reachable() {
    // A plugin has no other way to reach either, and both are what
    // you need to write anything deterministic.
    let (mut host, _dir) =
        host_with("fn on_tick(t) { log(\"\" + world_seed() + \"/\" + tick()); }");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    let logged = effects.iter().find_map(|e| match e {
        Effect::Log { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(logged.as_deref(), Some("4242/99"));
}

#[test]
fn block_properties_are_visible_to_scripts() {
    let (mut host, _dir) = host_with(
        "fn on_tick(t) { log(\"\" + is_solid(block_id(\"stone\")) + \" \" + is_air(0)); }",
    );
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view());
    let logged = effects.iter().find_map(|e| match e {
        Effect::Log { text, .. } => Some(text.clone()),
        _ => None,
    });
    assert_eq!(logged.as_deref(), Some("true true"));
}
