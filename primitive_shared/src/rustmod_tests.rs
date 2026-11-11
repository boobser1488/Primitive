use super::*;

fn stamp() -> Stamp {
    Stamp::new("tester", "1.0.0", Side::Both, 7, 9)
}

#[test]
fn a_stamp_from_this_build_is_accepted_by_this_build() {
    assert_eq!(stamp().refusal(7, Some(9)), None);
    // The dedicated server has no client to compare.
    assert_eq!(stamp().refusal(7, None), None);
}

#[test]
fn a_stamp_from_another_compiler_is_refused_and_says_which_compiler() {
    let mut other = stamp();
    other.rustc = fixed("1.0.0 0000");
    let why = other.refusal(7, Some(9)).expect("refused");
    assert!(why.contains("1.0.0 0000") && why.contains(RUSTC), "{why}");
}

#[test]
fn a_stamp_from_another_source_of_the_server_is_refused_naming_the_crate() {
    let why = stamp().refusal(8, Some(9)).expect("refused");
    assert!(why.contains("primitive_server"), "{why}");
    let why = stamp().refusal(7, Some(10)).expect("refused");
    assert!(why.contains("primitive_client"), "{why}");
}

#[test]
fn a_stamp_for_another_game_version_is_refused_before_anything_else_is_compared() {
    let mut other = stamp();
    other.game_version = fixed("0.0.1");
    other.rustc = fixed("nonsense");
    let why = other.refusal(7, Some(9)).expect("refused");
    assert!(why.contains("0.0.1"), "{why}");
}

#[test]
fn a_library_without_the_magic_is_not_a_mod() {
    let mut other = stamp();
    other.magic = *b"NOTAMOD!";
    assert!(other.refusal(7, Some(9)).unwrap().contains("no stamp"));
}

#[test]
fn a_mod_without_a_client_half_is_not_refused_by_a_client() {
    let server_only = Stamp::new("worldgen", "1.0.0", Side::Server, 7, 0);
    assert_eq!(server_only.refusal(7, Some(123)), None);
}

#[test]
fn names_and_versions_survive_the_fixed_arrays() {
    let s = stamp();
    assert_eq!(s.name(), "tester");
    assert_eq!(s.version(), "1.0.0");
    assert_eq!(s.side(), Some(Side::Both));
    // Cut, never overrun.
    let long: [u8; 4] = fixed("abcdefgh");
    assert_eq!(&long, b"abcd");
}

// ---------------------------------------------------------------- chains

crate::hook! {
    /// A test chain: doubles, or whatever the wraps make of it.
    mod twice: fn(x: &mut i64, by: i64) -> i64;
}

fn native_twice(x: &mut i64, by: i64) -> i64 {
    *x *= by;
    *x
}

fn add_one_after(x: &mut i64, by: i64, next: &twice::Next) -> i64 {
    next.call(x, by) + 1
}

fn square_first(x: &mut i64, by: i64, next: &twice::Next) -> i64 {
    *x *= *x;
    next.call(x, by)
}

fn replace(x: &mut i64, _by: i64, _next: &twice::Next) -> i64 {
    *x = -1;
    -1
}

#[test]
fn an_unwrapped_chain_is_the_native_function() {
    let hook = twice::Hook::default();
    assert!(hook.is_native());
    let mut x = 3;
    assert_eq!(hook.call(native_twice, &mut x, 2), 6);
    assert_eq!(x, 6);
}

#[test]
fn every_wrap_runs_and_the_last_registered_is_outermost() {
    let mut hook = twice::Hook::default();
    hook.wrap("a", add_one_after);
    hook.wrap("b", square_first);
    let mut x = 3;
    // b squares (9), a's next doubles (18), a adds one to what it returns.
    assert_eq!(hook.call(native_twice, &mut x, 2), 19);
    assert_eq!(hook.owners(), &["b".to_string(), "a".to_string()]);
}

#[test]
fn a_wrap_that_does_not_call_next_replaces_everything_under_it() {
    let mut hook = twice::Hook::default();
    hook.wrap("a", add_one_after);
    hook.wrap("b", replace);
    let mut x = 3;
    assert_eq!(hook.call(native_twice, &mut x, 2), -1);
    assert_eq!(x, -1);
}

/// **What a chain costs**, against calling the function directly: the
/// number for `docs/modding/rust-mods.md`. Ignored, because it is a measurement and
/// not a property -- run it with
/// `cargo test -p primitive_shared --lib rustmod::tests::what_a_call_through_a_chain_costs -- --ignored --nocapture`.
/// This crate is built at opt-level 2 even in a test build
/// (`[profile.dev.package.primitive_shared]`), so the numbers are an
/// optimised build's.
#[test]
#[ignore]
fn what_a_call_through_a_chain_costs() {
    use std::hint::black_box;
    use std::time::Instant;
    const N: u32 = 50_000_000;
    fn pass(x: &mut i64, next: &step::Next) {
        next.call(x)
    }
    fn native(x: &mut i64) {
        *x = black_box(*x).wrapping_mul(3).wrapping_add(1);
    }
    crate::hook! { mod step: fn(x: &mut i64); }

    let mut best = [f64::MAX; 3];
    for _ in 0..5 {
        let mut x = 1i64;
        let t = Instant::now();
        for _ in 0..N {
            native(black_box(&mut x));
        }
        best[0] = best[0].min(t.elapsed().as_secs_f64() * 1e9 / f64::from(N));

        let empty = black_box(step::Hook::default());
        let t = Instant::now();
        for _ in 0..N {
            empty.call(native, black_box(&mut x));
        }
        best[1] = best[1].min(t.elapsed().as_secs_f64() * 1e9 / f64::from(N));

        let mut one = step::Hook::default();
        one.wrap("pass", pass);
        let one = black_box(one);
        let t = Instant::now();
        for _ in 0..N {
            one.call(native, black_box(&mut x));
        }
        best[2] = best[2].min(t.elapsed().as_secs_f64() * 1e9 / f64::from(N));
        black_box(x);
    }
    println!(
        "[chain] direct {:.2} ns, through an empty chain {:.2} ns, through one wrap that passes on {:.2} ns",
        best[0], best[1], best[2]
    );
}

// ---------------------------------------------------------------- blocks

fn marble_like(name: &'static str) -> crate::blocks::BlockDef {
    crate::blocks::BlockDef { name, drop: None, ..*crate::blocks::definition(crate::types::BLOCK_STONE) }
}

fn grey() -> BlockLook {
    BlockLook { picture: vec![128; 16 * 16 * 4], boxes: Vec::new() }
}

#[test]
fn a_mod_block_is_a_block_everywhere_the_game_asks() {
    let mut content = Content::new("tests");
    let kind = content.block(marble_like("test_slab_of_quartz"), grey()).expect("room");
    assert!(MOD_KINDS.contains(&kind));
    assert_eq!(crate::blocks::definition(kind).name, "test_slab_of_quartz");
    assert_eq!(crate::blocks::definition(kind).id, kind);
    assert!(crate::blocks::is_defined(kind));
    assert!(crate::types::is_known_block(kind));
    assert_eq!(crate::types::block_drop(kind), Some(kind), "it drops itself unless the mod says otherwise");
    assert_eq!(mod_block_named("test_slab_of_quartz"), Some(kind));
}

#[test]
fn the_same_block_added_twice_is_one_block() {
    let first = Content::new("tests").block(marble_like("test_twice_added"), grey()).unwrap();
    let second = Content::new("tests").block(marble_like("test_twice_added"), grey()).unwrap();
    assert_eq!(first, second);
}

#[test]
fn a_picture_of_the_wrong_size_is_refused_by_name() {
    let why = Content::new("tests")
        .block(marble_like("test_bad_picture"), BlockLook { picture: vec![0; 10], boxes: Vec::new() })
        .unwrap_err();
    assert!(why.contains("test_bad_picture"), "{why}");
}

#[test]
fn a_mod_block_may_not_take_the_name_of_one_of_the_games() {
    let why = Content::new("tests").block(marble_like("stone"), grey()).unwrap_err();
    assert!(why.contains("stone"), "{why}");
}

#[test]
fn a_kind_in_the_mods_range_nobody_added_is_still_unknown() {
    assert_eq!(crate::blocks::definition(MOD_KINDS.end - 1).name, "?");
    assert!(!crate::blocks::is_defined(MOD_KINDS.end - 1));
}

#[test]
fn the_mods_range_is_past_every_block_the_game_has() {
    for def in crate::blocks::BLOCKS {
        assert!(!MOD_KINDS.contains(&def.id), "{} sits in the mods' range", def.name);
    }
    assert!(usize::from(MOD_KINDS.end) <= 1024);
}

/// **The engine core and the engine's light answer in this crate's
/// fingerprint.** `Chunk` and `ChunkPos` live in `bad_engine_core` since Bad
/// Engine step 4 and `LightMap` in `bad_engine_voxel` since step 6, and the
/// build script hashes only this crate's `src/`: unfolded, a field added to
/// a chunk or a light map would leave the number a mod is checked by where
/// it was. The core first and the light after it, in the order they moved,
/// and the door (`bad_engine_net`, step 10a-ii) after them: `secure`'s
/// `ServerKey` and sealed halves are handed out under this crate's names.
#[test]
fn the_shared_fingerprint_folds_in_the_engine_core() {
    assert_ne!(FINGERPRINT, hex(env!("PRIMITIVE_ABI_FINGERPRINT")), "the engine core was not folded in");
    let with_core = fold(hex(env!("PRIMITIVE_ABI_FINGERPRINT")), bad_engine_core::FINGERPRINT);
    let with_light = fold(with_core, bad_engine_voxel::FINGERPRINT);
    assert_eq!(FINGERPRINT, fold(with_light, bad_engine_net::FINGERPRINT));
    assert_eq!(STAMP_LAYOUT, 1, "the stamp's own layout is frozen; folding is how it carries more");
}

/// **A block a mod adds is lit as itself, not as the unknown block it was.**
/// The light reads a table filled the first time anything lit a chunk
/// (`block_table`), and in a test binary or a game that table is filled
/// long before a mod claims a kind; `block_table::refresh`, which the
/// loader calls after a mod's content runs, is what makes the rows say
/// what the mod's row says. A glowing, see-through block, so a stale row
/// -- the unknown block is a dark opaque cube -- differs from it.
#[test]
fn a_mod_block_is_lit_by_its_own_row_once_the_loader_refreshes_the_table() {
    use crate::block_table::{block_table, facts_of, refresh};
    let table = block_table();
    let glass = crate::blocks::BlockDef { emission: 9, opacity: 2, ..marble_like("test_glowing_glass") };
    let kind = Content::new("tests").block(glass, grey()).expect("room");
    refresh(&[kind]);
    let row = table.get(kind);
    assert_eq!(row, facts_of(kind));
    assert_eq!((row.emission(), row.opacity(), row.is_opaque()), (9, 2, false));
}
