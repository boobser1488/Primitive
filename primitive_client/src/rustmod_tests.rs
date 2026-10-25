use super::*;

fn registers_everything(registrar: &mut ClientRegistrar) {
    registrar.player_step(still);
    registrar.on_frame(|_| {});
    registrar.on_message("tester:hello", |_, _| {}).unwrap();
    assert!(registrar.on_message("tester:hello", |_, _| {}).is_err(), "a channel is one mod's");
    registrar.render_pass("tint", "fn mod_pass(colour: vec4<f32>, uv: vec2<f32>) -> vec4<f32> { return colour; }");
}

static STILL_STEPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Replaces the step: the body does not move, and the step is counted.
#[allow(clippy::too_many_arguments)]
fn still(
    _player: &mut Player,
    _chunks: &ChunkManager,
    _others: &[DVec3],
    _wish_dir: Vec3,
    _look: Vec3,
    _jump_pressed: bool,
    _jump_held: bool,
    _sprinting: bool,
    _dt: f32,
    _next: &player_step::Next,
) {
    STILL_STEPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

#[test]
fn a_client_without_mods_steps_the_body_with_the_games_own_function() {
    let hooks = ClientHooks::build(RustModSet::empty());
    assert!(hooks.step_chain().is_none(), "an empty chain would still cost every step a call through it");
    assert!(hooks.frame.is_empty() && hooks.messages.is_empty() && hooks.passes.is_empty() && hooks.door.is_empty());
}

#[test]
fn a_mods_client_half_registers_what_it_asked_for() {
    let set = RustModSet::in_process(vec![crate::in_process_rust_mod!(
        name: "tester",
        version: "1.0.0",
        side: Both,
        client: registers_everything,
    )]);
    let hooks = ClientHooks::build(set);
    let chain = hooks.step_chain().expect("the step is wrapped");
    assert_eq!(chain.owners(), &["tester".to_string()]);
    assert_eq!(hooks.frame.len(), 1);
    assert_eq!(hooks.messages.get("tester:hello").map(|(owner, _)| owner.as_str()), Some("tester"));
    assert_eq!(hooks.passes.len(), 1);
    assert_eq!(hooks.door, vec![ModTag { name: "tester".to_string(), version: "1.0.0".to_string() }]);
}

/// **A wrap that does not call `next` replaces the step**: the body asked
/// to fall stays where it is, which only the mod's function could have
/// decided.
#[test]
fn a_mod_that_replaces_the_step_is_the_step() {
    let set = RustModSet::in_process(vec![crate::in_process_rust_mod!(
        name: "still",
        version: "1.0.0",
        side: Client,
        client: registers_everything,
    )]);
    let hooks = ClientHooks::build(set);
    let chunks = ChunkManager::new(2);
    let mut player = Player::new(DVec3::new(0.5, 80.0, 0.5), 4.3);
    player.velocity = Vec3::new(0.0, -10.0, 0.0);
    player.chain = hooks.step_chain();
    let before = STILL_STEPS.load(std::sync::atomic::Ordering::Relaxed);
    player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 0.1);
    assert!(STILL_STEPS.load(std::sync::atomic::Ordering::Relaxed) > before, "the mod's step was not called");
    assert_eq!(player.position, DVec3::new(0.5, 80.0, 0.5));
    assert_eq!(player.velocity, Vec3::new(0.0, -10.0, 0.0), "the game's step ran under a wrap that replaced it");
}

/// The client's fingerprint is a real one: a build script ran.
#[test]
fn the_client_has_a_fingerprint() {
    assert_ne!(FINGERPRINT, 0);
    assert_ne!(FINGERPRINT, SERVER_FINGERPRINT);
}

/// **The engine crates the client links answer in its fingerprint**: the
/// number a mod is checked by is not the client's own source hash alone,
/// so a layout that moved into `bad_engine_ui` (a widget a mod is handed)
/// still refuses a mod built before it moved.
#[test]
fn the_clients_fingerprint_folds_in_the_engine_crates_it_links() {
    use primitive_shared::rustmod::hex;
    assert_ne!(FINGERPRINT, hex(env!("PRIMITIVE_ABI_FINGERPRINT")), "nothing was folded in");
    for engine in [bad_engine_platform::FINGERPRINT, bad_engine_audio::FINGERPRINT, bad_engine_ui::FINGERPRINT] {
        assert_ne!(engine, 0, "an engine crate's build script did not run");
    }
}
