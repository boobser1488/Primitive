use super::*;

fn tag(name: &str, version: &str) -> ModTag {
    ModTag { name: name.to_string(), version: version.to_string() }
}

#[test]
fn the_same_mods_on_both_ends_open_the_door() {
    let both = [tag("low_gravity", "1.0.0"), tag("ping_pong", "1.0.0")];
    assert_eq!(compare(&both, &both), None);
    assert_eq!(compare(&[], &[]), None);
}

#[test]
fn a_client_without_the_servers_mod_is_told_which_mod_and_which_version() {
    let why = compare(&[tag("low_gravity", "1.0.0")], &[]).expect("refused");
    assert!(why.contains("low_gravity 1.0.0") && why.contains("you do not have it"), "{why}");
}

#[test]
fn a_client_with_a_mod_the_server_lacks_is_told_so() {
    let why = compare(&[], &[tag("marble_block", "1.0.0")]).expect("refused");
    assert!(why.contains("marble_block") && why.contains("this server does not"), "{why}");
}

#[test]
fn two_versions_of_one_mod_are_named_both() {
    let why = compare(&[tag("ping_pong", "1.1.0")], &[tag("ping_pong", "1.0.0")]).expect("refused");
    assert!(why.contains("1.1.0") && why.contains("1.0.0"), "{why}");
}

#[test]
fn a_server_with_no_mods_has_the_games_own_functions_everywhere() {
    let hooks = ServerHooks::build(RustModSet::empty());
    assert!(hooks.is_empty());
}

fn wraps_the_terrain(registrar: &mut ServerRegistrar) {
    registrar.generate_chunk(flatten);
    registrar.on_message("tester:hello", |_, _, _| {}).unwrap();
    assert!(registrar.on_message("tester:hello", |_, _, _| {}).is_err(), "a channel is one mod's");
}

fn flatten(gen: &WorldGen, pos: ChunkPos, next: &generate_chunk::Next) -> Chunk {
    let mut chunk = next.call(gen, pos);
    for block in chunk.blocks.iter_mut() {
        *block = primitive_shared::types::BLOCK_STONE;
    }
    chunk
}

#[test]
fn a_mods_server_half_wraps_what_it_asked_for_and_only_that() {
    let set = RustModSet::in_process(vec![crate::in_process_mod!(
        name: "tester",
        version: "1.0.0",
        side: Server,
        server: wraps_the_terrain,
    )]);
    let hooks = ServerHooks::build(set);
    assert!(!hooks.generate_chunk.is_native());
    assert_eq!(hooks.generate_chunk.owners(), &["tester".to_string()]);
    assert!(hooks.judge_move.is_native());
    // A server-side mod is not one the door asks a client for.
    assert!(hooks.door.is_empty());
    let gen = WorldGen::new(1);
    let chunk = hooks.generate_chunk.call(native_generate_chunk, &gen, ChunkPos { x: 0, z: 0 });
    assert!(chunk.blocks.iter().all(|&b| b == primitive_shared::types::BLOCK_STONE));
}

#[test]
fn a_mod_on_both_ends_is_one_the_door_asks_for() {
    let set = RustModSet::in_process(vec![crate::in_process_mod!(name: "both_ends", version: "2.0.0", side: Both)]);
    assert_eq!(set.door(), vec![tag("both_ends", "2.0.0")]);
}

#[test]
fn a_world_whose_server_wraps_the_terrain_makes_that_terrain() {
    let set = RustModSet::in_process(vec![crate::in_process_mod!(
        name: "flat_world",
        version: "1.0.0",
        side: Server,
        server: wraps_the_terrain,
    )]);
    let options = crate::RunOptions { rust_mods: Some(set), ..crate::RunOptions::embedded() };
    let settings = crate::settings::ServerSettings { world_dir: String::new(), ..Default::default() };
    let ctx = crate::test_context(settings, options);
    let chunk = ctx.world.generate(ChunkPos { x: 3, z: -2 });
    assert!(chunk.blocks.iter().all(|&b| b == primitive_shared::types::BLOCK_STONE));
}
