//! **The Rust mods, played.** Each example mod in `mods/` compiled into
//! this test from its own source (`#[path]` below) and run on both ends of
//! a real server and a real client: the jump, the block, the message, the
//! picture -- and the door that refuses a client without them.
//!
//! What is not exercised here is the `dlopen` itself: a library built for
//! this test binary would have to be built with the test's own features and
//! `cfg(test)`, which no mod is. The loader is exercised by the game, with
//! the libraries `cargo build -p <mod>` makes (`docs/modding/rust-mods.md`), and its
//! refusals by `primitive_shared::rustmod`'s and `primitive_server::rustmod`'s
//! tests. Everything after the `dlopen` -- the registrars, the chains, the
//! door, the wire, the passes -- is the game's own code, and is what these
//! play.

use super::*;
use crate::rustmod::RustModSet;
use primitive_shared::types as t;

#[path = "../../../mods/low_gravity/src/hooks.rs"]
mod low_gravity;
#[path = "../../../mods/marble_block/src/hooks.rs"]
mod marble_block;
#[path = "../../../mods/ping_pong/src/hooks.rs"]
mod ping_pong;
#[path = "../../../mods/sepia/src/hooks.rs"]
mod sepia;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server put the player back: {:?}", s.corrections);
}

fn low_gravity_set() -> &'static RustModSet {
    RustModSet::in_process(vec![crate::in_process_rust_mod!(
        name: "low_gravity",
        version: "1.0.0",
        side: Both,
        server: low_gravity::server,
        client: low_gravity::client,
    )])
}

/// One jump from standing, and how high the feet went above where they
/// started.
fn jump(s: &mut Scenario) -> f64 {
    let ground = s.player.position.y;
    s.hold(Action::Jump);
    s.frame();
    s.release(Action::Jump);
    let mut peak = ground;
    let mut left_the_ground = false;
    for _ in 0..(60 * 6) {
        s.frame();
        peak = peak.max(s.player.position.y);
        left_the_ground |= !s.player.grounded;
        if left_the_ground && s.player.grounded {
            break;
        }
    }
    assert!(left_the_ground, "the jump never left the ground");
    // A second on the ground, for whatever the server says about the
    // landing to come back.
    s.seconds(1.0);
    peak - ground
}

/// **A quarter of the gravity, on both ends: four times the height, and
/// not one correction.** The client's step is the mod's (`player_step`),
/// the server's judgement is the mod's (`judge_move`) and so is what the
/// landing costs (`fall_damage`) -- so a jump that rises nearly six blocks
/// with nothing under it is not "climbed 4.0 blocks without ground
/// contact", and coming down from it breaks nothing.
#[test]
fn a_quarter_of_the_gravity_jumps_four_times_as_high_and_the_server_corrects_nothing() {
    let mut s = Scenario::with_mods(scenario_settings(), low_gravity_set());
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    let health = s.health;
    let height = jump(&mut s);
    let expected = f64::from(low_gravity::jump_height());
    assert!(
        height > expected * 0.85 && height < expected * 1.1,
        "the jump rose {height:.2} blocks; a quarter of the gravity is {expected:.2} (the game's own is 1.45)"
    );
    assert!(height > 4.0, "{height:.2} blocks is within what the anticheat allows anyway: the test proves nothing");
    // ...and again, for a run of hops the hover clock could catch.
    let again = jump(&mut s);
    assert!(again > 4.0, "the second jump rose {again:.2}");
    no_corrections(&s);
    assert_eq!(s.health, health, "a landing from a low-gravity jump cost health");
}

/// **...and the same client against a server without the mod's half is put
/// back**: the reason the mod has two halves, played. The client-side wrap
/// alone, on a server that judges by the game's gravity.
#[test]
fn a_low_gravity_client_on_a_server_that_does_not_know_it_is_corrected() {
    let only_the_client = RustModSet::in_process(vec![crate::in_process_rust_mod!(
        name: "low_gravity_client_only",
        version: "1.0.0",
        side: Client,
        client: low_gravity::client,
    )]);
    let mut s = Scenario::with_mods(scenario_settings(), only_the_client);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    s.seconds(0.5);
    let height = jump(&mut s);
    assert!(height > 4.0, "the client's half did not lift the jump: {height:.2}");
    assert!(
        s.corrections.iter().any(|c| c.contains("without ground contact")),
        "a server judging by the game's gravity let a {height:.2}-block jump through: {:?}",
        s.corrections
    );
}

/// Holds the button on `cell` until it is gone, the way a player digs.
fn dig_out(s: &mut Scenario, cell: (i32, i32, i32)) {
    let found = [0.5f64, 0.3, 0.7].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(found, "{:?} could not be aimed at", s.block(cell).map(t::block_name));
    s.input.breaking = true;
    let gone = s.until(20.0, |s| s.block(cell).is_none_or(|b| b == t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(gone, "it would not break: {:?}", s.block(cell).map(t::block_name));
}

/// Puts the held block on top of `under`, the way a player does: aimed at
/// its top face, a right click.
fn place_on(s: &mut Scenario, under: (i32, i32, i32), block: BlockId) {
    let cell = (under.0, under.1 + 1, under.2);
    s.look_at_face(under, (0, 1, 0));
    s.frame();
    s.use_aimed();
    let placed = s.until(5.0, |s| s.block(cell) == Some(block));
    assert!(placed, "the block was not placed: {:?} at {cell:?}", s.block(cell).map(t::block_name));
}

/// **A block a mod added is placed from the hotbar, drawn as its model,
/// broken by hand back into the pack, and still standing after the world
/// is saved and opened again.** The id is the mod's (`MOD_KINDS`), the row
/// is the mod's, and the server's anticheat, the client's mesher and the
/// save all read it as one of the game's.
#[test]
fn a_mods_block_is_placed_drawn_broken_and_outlives_a_restart() {
    let dir = std::env::temp_dir().join(format!("primitive-scenario-marble-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder for the world");
    let set = RustModSet::in_process(vec![crate::in_process_rust_mod!(
        name: "marble_block",
        version: "1.0.0",
        side: Both,
        content: marble_block::content,
    )]);
    let marble = primitive_shared::rustmod::mod_block_named(marble_block::NAME).expect("the mod added its block");
    assert!(primitive_shared::rustmod::MOD_KINDS.contains(&marble));
    let mut settings = scenario_settings();
    settings.world_dir = dir.to_string_lossy().into_owned();
    let (x0, z) = FIELD;
    let kept = (x0 + 2, GROUND + 1, z);
    let broken = (x0 + 2, GROUND + 1, z + 2);
    {
        let mut s = Scenario::with_mods(settings.clone(), set);
        s.stand_at(feet_on(x0, z + 1));
        s.give(marble, 4);
        s.select(marble);
        let chunk = ChunkPos::from_world(kept.0, kept.2);
        let before = s.mesh(chunk).vertices.len();
        place_on(&mut s, (kept.0, GROUND, kept.2), marble);
        assert_eq!(s.server().block_at(kept.0, kept.1, kept.2), Some(marble), "the server does not have it");
        // **Its model, not a cube**: three boxes are seventy-two corners
        // where a cube has twenty-four at most.
        let after = s.mesh(chunk).vertices.len();
        assert!(after >= before + 48, "the column was drawn as {} corners: a cube, not its model", after - before);
        s.look_at_face(kept, (-1, 0, 0));
        s.shot("mods/marble_column");
        // A second one, put down and taken back up by hand.
        place_on(&mut s, (broken.0, GROUND, broken.2), marble);
        let held = s.inventory.count(marble);
        dig_out(&mut s, broken);
        // It falls out as a thing lying on the ground, as any block does,
        // and is picked up by hand.
        let lying = s.until(3.0, |s| !s.server().items_of(marble).is_empty());
        assert!(lying, "a broken column left nothing on the ground");
        s.seconds(0.5);
        let at = s.server().items_of(marble)[0];
        s.pick_up_at(DVec3::new(at.0, at.1, at.2));
        let back = s.until(5.0, |s| s.inventory.count(marble) > held);
        assert!(back, "a broken column did not come back into the pack");
        no_corrections(&s);
        // Dropped: the last client stops the server, and a stop saves.
    }
    let mut s = Scenario::with_mods(settings, set);
    assert_eq!(s.server().block_at(kept.0, kept.1, kept.2), Some(marble), "the column did not outlive the restart");
    let seen = s.until(10.0, |s| s.block(kept) == Some(marble));
    assert!(seen, "after the restart the client does not see the column: {:?}", s.block(kept).map(t::block_name));
    let _ = std::fs::remove_dir_all(&dir);
}

/// **A mod's message goes from the client to the server and back.** The
/// client's half pings every two seconds on its own channel; the server's
/// half hears it and answers on another; the client's half hears that.
#[test]
fn a_mods_message_reaches_the_server_and_its_answer_comes_back() {
    let set = RustModSet::in_process(vec![crate::in_process_rust_mod!(
        name: "ping_pong",
        version: "1.0.0",
        side: Both,
        server: ping_pong::server,
        client: ping_pong::client,
    )]);
    let pings = ping_pong::PINGS_HEARD.load(std::sync::atomic::Ordering::Relaxed);
    let pongs = ping_pong::PONGS_HEARD.load(std::sync::atomic::Ordering::Relaxed);
    let mut s = Scenario::with_mods(scenario_settings(), set);
    let answered = s.until(10.0, |_| ping_pong::PONGS_HEARD.load(std::sync::atomic::Ordering::Relaxed) > pongs);
    assert!(answered, "no pong came back");
    assert!(ping_pong::PINGS_HEARD.load(std::sync::atomic::Ordering::Relaxed) > pings, "the server never heard a ping");
    // ...and the game's own traffic is untouched by it.
    no_corrections(&s);
}

/// The sepia mod's own WGSL, as the game wraps it, is a valid shader on a
/// whole atlas and on one split as a phone splits it -- checked without a
/// graphics card, so a machine with none still knows.
#[test]
fn the_sepia_mods_pass_is_a_valid_shader_whole_and_split() {
    use crate::engine::texture::AtlasSplit;
    let pass = crate::rustmod::ModPass { owner: "sepia".into(), name: "sepia".into(), wgsl: sepia::WGSL.into() };
    for ceiling in [2048, 256] {
        let text = AtlasSplit::new(700, ceiling).specialise(crate::engine::mod_pass::source(&pass).into());
        crate::engine::mod_pass::validates(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    }
}

/// **A pass of the mod's own over the frame**: the scenario's picture, then
/// the sepia mod's WGSL drawn over it through the renderer's own mod-pass
/// path -- the same copy, the same specialised shader. Every pixel after is
/// sepia (red at least green at least blue), where the picture before had
/// a blue sky. Both are written to `PRIMITIVE_SCENARIO_SHOTS` when it is set.
#[test]
fn a_mods_pass_turns_the_frame_sepia() {
    let set = RustModSet::in_process(vec![crate::in_process_rust_mod!(
        name: "sepia",
        version: "1.0.0",
        side: Client,
        client: sepia::client,
    )]);
    let mut s = Scenario::with_mods(scenario_settings(), set);
    let (x0, z) = FIELD;
    s.stand_at(feet_on(x0, z));
    // Along the field and a little up: grass, the horizon and the sky.
    s.face(0.0);
    s.camera.pitch = 0.1;
    s.seconds(0.5);
    assert_eq!(s.net.mods.passes.len(), 1, "the mod's pass was not registered");
    let Some((device, queue, textures)) = shots::gpu() else {
        println!("[scenario] no GPU adapter; the sepia pass is checked as WGSL only (engine::mod_pass)");
        return;
    };
    let plain = shots::render(&s, &[]).expect("a picture");
    let toned = crate::engine::mod_pass::over_image(device, queue, &textures.binding(), &s.net.mods.passes, &plain)
        .unwrap_or_else(|e| panic!("the sepia pass did not run: {e}"));
    if let Ok(dir) = std::env::var("PRIMITIVE_SCENARIO_SHOTS") {
        let dir = std::path::Path::new(&dir).join("mods");
        let _ = std::fs::create_dir_all(&dir);
        plain.save(dir.join("sepia_before.png")).expect("write png");
        toned.save(dir.join("sepia_after.png")).expect("write png");
        println!("[scenario] {}", dir.join("sepia_after.png").display());
    }
    let blue = plain.pixels().filter(|p| p.0[2] > p.0[0].saturating_add(10)).count();
    assert!(blue > 1000, "the picture before the pass has no sky to turn: {blue} blue pixels");
    let off = toned.pixels().filter(|p| !(p.0[0] >= p.0[1] && p.0[1] >= p.0[2])).count();
    assert_eq!(off, 0, "{off} pixels after the pass are not sepia");
    // ...and it is the picture, toned -- not a flat fill.
    let lightest = toned.pixels().map(|p| p.0[0]).max().unwrap_or(0);
    let darkest = toned.pixels().map(|p| p.0[0]).min().unwrap_or(0);
    assert!(lightest - darkest > 60, "the toned picture is flat: {darkest}..{lightest}");
}

/// **A client without the server's mods is turned away at the door, and
/// told which.** The server runs two mods both ends need; a client with
/// neither knocks; what its player reads names both mods and their
/// versions, in the player's language -- not "protocol error", and not a
/// world where blocks are missing and every jump is corrected.
#[test]
fn a_client_without_the_servers_mods_is_refused_with_their_names() {
    let set = RustModSet::in_process(vec![
        crate::in_process_rust_mod!(name: "low_gravity", version: "1.0.0", side: Both, server: low_gravity::server, client: low_gravity::client),
        crate::in_process_rust_mod!(name: "ping_pong", version: "1.0.0", side: Both, server: ping_pong::server, client: ping_pong::client),
        // A client-side mod is nobody's business at the door.
        crate::in_process_rust_mod!(name: "sepia", version: "1.0.0", side: Client, client: sepia::client),
    ]);
    // The player with the mods gets in: `with_mods` would have panicked.
    let s = Scenario::with_mods(scenario_settings(), set);
    let said = s.knock_without_mods(crate::ui::lang::Language::English).expect("a client without the mods was let in");
    for needed in ["low_gravity 1.0.0", "ping_pong 1.0.0"] {
        assert!(said.contains(needed), "the refusal does not name {needed}: {said}");
    }
    assert!(!said.contains("sepia"), "a client-side mod was asked for at the door: {said}");
    let russian = s.knock_without_mods(crate::ui::lang::Language::Russian).expect("let in the second time");
    assert!(russian.starts_with("моды на сервере и у вас не совпадают"), "{russian}");
    println!("[scenario] the door says: {said}");
}
