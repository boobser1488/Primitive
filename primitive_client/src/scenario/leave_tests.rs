//! LEAVE WORLD, with the mods that ship in this repository loaded.
//!
//! **The bug a player found:** "при покидании мира игра зависает и
//! вылетает". Leaving a world froze the game and then took it down, and
//! no `crash.log` was written because nothing panicked -- the process
//! faulted, in a mod's library, after the server had closed it. Two
//! crash dumps of the owner's (2 October, 14:40 and 14:51) showed a
//! tokio worker inside `dypt.dll` / `flight.dll` while the libraries were
//! being closed beside it; scripted leaves reproduced it, a crash in
//! roughly one leave in five, every one of them *after* the host had
//! closed the libraries.
//!
//! Two things were running mod code the host was about to unmap: a
//! hook the host itself had called on another thread (a connection's
//! task telling the mods `PlayerLeft` as the socket closed), and a thread
//! the mod had started (dypt's script worker, which answered "quit" and
//! *then* ran its own way out). See `primitive_server::mods::Gate` for the
//! first and `THREADS` in `mods/dypt` for the second.
//!
//! A scenario rather than a unit test because the failure is a process
//! dying, and the only thing that dies the same way is the real server
//! with the real libraries loaded into this process, left the way the
//! pause menu leaves it: the client says goodbye and the server is
//! stopped (`Scenario`'s `Drop` is `LEAVE WORLD`'s two lines). Many
//! times, because one leave in five is not one leave in one.

use std::time::{Duration, Instant};

use primitive_shared::protocol::ServerMessage;

use super::{scenario_settings, Scenario};

/// The repository's own mod folder: dypt and its script mods, flight,
/// greeter, pathfinder -- the folder a game run from the repository
/// loads (`settings::resolve_mods_dir`).
fn shipped_mods() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../mods")
}

/// How long a leave may take. Generous on purpose -- a debug build on a
/// busy machine stops a server slowly -- and still far short of what the
/// player saw, which was a game that did not come back at all.
const LEAVE_LIMIT: Duration = Duration::from_secs(15);

#[test]
fn leaving_a_world_with_the_shipped_mods_loaded_comes_back_every_time() {
    let mods = shipped_mods();
    assert!(mods.is_dir(), "no mod folder at {}", mods.display());
    // The libraries are Windows ones; anywhere else the folder loads
    // nothing and there is nothing for this to catch -- but it still
    // has to leave cleanly, so it still runs.
    let has_libraries = cfg!(windows) && mods.join("dypt").join("dypt.dll").is_file();

    for round in 0..8 {
        let settings = primitive_server::settings::ServerSettings {
            mod_dir: mods.to_string_lossy().into_owned(),
            ..scenario_settings()
        };
        let mut world = Scenario::with(settings);
        // Long enough for every mod's `on_join` to have run and been
        // answered: dypt's script mod greets the player in chat, from its
        // own thread, through the host.
        let greeted = world.until(5.0, |s| {
            s.heard_any(|m| matches!(m, ServerMessage::Chat { text, .. } if text.contains("/dypt list")))
        });
        if has_libraries {
            // **Every round, not just the first.** A library closed and
            // opened again has to come back whole: a mod that kept a
            // static from the last world (dypt remembers what it
            // subscribed to) would greet nobody in the second.
            assert!(greeted, "round {round}: dypt's welcome script never greeted the player");
        }

        let leaving = Instant::now();
        drop(world);
        let took = leaving.elapsed();
        assert!(
            took < LEAVE_LIMIT,
            "round {round}: leaving the world took {took:?} -- the game would have looked frozen"
        );
    }
}
