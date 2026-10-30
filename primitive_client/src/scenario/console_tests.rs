//! **The developer console, played**: opened on its key, a setting typed and
//! seen in the world, an `autoexec` and a bind, and the server's commands asked
//! of a server that answers yes and of one that answers no.
//!
//! Through the game's own doors on both sides: the keys go to the same
//! `Console::key` the frame's keyboard handler calls, the scripts are stepped
//! by the same `commands::step`, a setting is applied by the game's
//! `apply_view`, and `give` is a chat `/give` the real server judges -- so a
//! console that quietly took a shortcut round the server's permission would go
//! red here rather than on somebody's server.

use super::*;
use crate::console::Keyed;
use primitive_shared::types::BLOCK_FLINT;

/// A `cfg` folder of the test's own, empty, with `autoexec` in it if given.
fn cfg_folder(name: &str, autoexec: Option<&str>) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("primitive-console-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a cfg folder");
    if let Some(text) = autoexec {
        std::fs::write(dir.join("autoexec.cfg"), text).expect("an autoexec");
    }
    dir
}

/// The console opened on its key, `line` typed into it and sent.
fn type_command(s: &mut Scenario, line: &str) {
    if !s.console.is_open() {
        assert_eq!(s.console_key(Key::Backquote, "`"), Keyed::Opened);
    }
    s.console_type(line);
    assert_eq!(s.console.typed_text(), line, "the line typed is the line in the box");
    s.console_key(Key::Enter, "\r");
}

#[test]
fn the_console_opens_on_its_key_sets_the_view_runs_its_autoexec_and_fires_a_bind() {
    let dir = cfg_folder("play", Some("// the player's own\nfov 95\nbind f6 \"view 2\"\n"));
    let mut s = Scenario::new();
    let before = s.chunks.render_distance();
    s.use_console(dir.clone());
    s.frames(3);
    // The autoexec ran at start: the field of view is the setting's and the
    // camera's both.
    assert_eq!(s.settings().fov_degrees, 95.0, "the autoexec did not set the field of view");
    assert!((s.camera.fov_y_radians - 95f32.to_radians()).abs() < 1e-4, "the camera was not told");

    // The key left of 1 opens it, and the key's own letter is not typed.
    type_command(&mut s, "view 8");
    s.frames(3);
    assert_eq!(s.settings().render_distance_chunks, 8, "view 8 did not reach the setting");
    let applied = s.chunks.render_distance();
    assert_eq!(applied, 8.min(s.welcome.server_view_distance), "the setting was not applied to the world");
    assert_ne!(applied, before, "the view distance the world keeps did not change");

    // Shut, a bound key is the bind's.
    assert_eq!(s.console_key(Key::Backquote, "`"), Keyed::Closed);
    s.console_key(Key::F6, "");
    s.frames(3);
    assert_eq!(s.settings().render_distance_chunks, 2, "the bind from the autoexec did not fire");
    assert_eq!(s.chunks.render_distance(), 2);

    // In a world of one's own the host is the operator, and `give` is the
    // server's `/give` -- the flint arrives in the pack from the server.
    let had = s.inventory.count(BLOCK_FLINT);
    type_command(&mut s, "give flint 3");
    let given = s.until(10.0, |s| s.inventory.count(BLOCK_FLINT) >= had + 3);
    assert!(given, "the console's give did not reach the pack: {:?}", s.console.state.log);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn on_a_server_where_the_player_is_not_an_operator_the_consoles_give_is_refused() {
    let dir = cfg_folder("refused", None);
    let mut s = Scenario::not_an_operator(scenario_settings());
    s.use_console(dir.clone());
    let had = s.inventory.count(BLOCK_FLINT);
    type_command(&mut s, "give flint 3");
    // The server's answer, exactly as it answers the chat's `/give`.
    let refused = s.until(10.0, |s| s.heard.iter().any(|m| format!("{m:?}").contains("operator-only")));
    assert!(refused, "the server never said no: {:?}", s.heard.iter().rev().take(5).collect::<Vec<_>>());
    s.seconds(1.0);
    assert_eq!(s.inventory.count(BLOCK_FLINT), had, "a player who is not an operator was given flint");
    // ...and the console sent it as a command and nothing else: no new
    // message, no way round the server.
    assert!(
        s.console.state.log.iter().any(|l| l.text == "sent /give flint 3"),
        "{:?}",
        s.console.state.log
    );
    let _ = std::fs::remove_dir_all(dir);
}
