//! The world's hour is counted in the world's ticks.
//!
//! It was counted by the wall (`WorldClock::origin` was an `Instant`), so the
//! sun went on moving through everything that stops a world: a server held
//! still under a phone in a pocket (`Server::set_paused`, whose note says "no
//! clock"), a scenario whose ticks are its frames, a server too slow for its
//! own tick rate. Everything else the world does -- hunger, growth, fires,
//! weather -- is billed by the tick, and the hour now is too.

use std::time::Duration;

use primitive_server::settings::ServerSettings;
use primitive_server::RunOptions;

fn settings() -> ServerSettings {
    ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        server_name: "test".to_string(),
        world_dir: String::new(),
        plugin_dir: String::new(),
        stats_interval_secs: 0.0,
        ..Default::default()
    }
}

/// A second of the day, in days, on these settings.
fn second() -> f64 {
    1.0 / f64::from(settings().day_length_seconds)
}

#[tokio::test]
async fn a_world_held_still_keeps_its_hour() {
    let server = primitive_server::start(settings(), RunOptions::embedded()).await.expect("start");
    tokio::time::sleep(Duration::from_millis(300)).await;
    server.set_paused(true);
    // One tick may already have been under way when the flag went up.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let held = f64::from(server.world_days());
    tokio::time::sleep(Duration::from_secs(2)).await;
    let moved = (f64::from(server.world_days()) - held) / second();
    assert!(moved.abs() < 0.06, "the hour moved {moved:.2} s while the world was held still");

    server.set_paused(false);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let moved = (f64::from(server.world_days()) - held) / second();
    assert!(moved > 0.5, "the hour never started again: {moved:.2} s in a second let go");
    server.stop().await;
}

/// **A world saved by the wall's clock opens on the same day and hour.** The
/// save is the clock's reading as text (`clock.txt`, `stores::clock`), and
/// nothing about counting in ticks changed what is written or read: a world
/// opens at the reading it was left at, and a save after twenty ticks is that
/// reading and a second.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_world_saved_on_the_walls_clock_opens_at_the_same_day_and_hour() {
    let dir = std::env::temp_dir().join(format!("primitive_clock_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("world dir");
    // What the wall-clock server wrote: day twelve, six in the evening.
    std::fs::write(dir.join("clock.txt"), "12.75\n").expect("clock file");
    let settings = ServerSettings { world_dir: dir.display().to_string(), ..settings() };
    let server = primitive_server::start(settings, RunOptions::embedded().ticks_by_hand()).await.expect("start");
    let opened = f64::from(server.world_days());
    assert!((opened - 12.75).abs() * f64::from(self::settings().day_length_seconds) < 0.1, "the world opened on {opened}, not 12.75");

    server.ask_for_ticks(20);
    assert!(server.wait_for_ticks(20, Duration::from_secs(30)), "the ticks never ran");
    server.console_command("/save");
    let saved: f64 = std::fs::read_to_string(dir.join("clock.txt")).expect("saved clock").trim().parse().expect("a number");
    let moved = (saved - 12.75) / second();
    assert!((moved - 1.0).abs() < 0.1, "twenty ticks saved as {moved:.2} s of the day");
    server.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

// On more than one thread: `wait_for_ticks` blocks, and on the test's one
// thread it would block the tick loop it is waiting for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_hour_is_the_ticks_the_world_has_run_and_not_the_wall() {
    let server = primitive_server::start(settings(), RunOptions::embedded().ticks_by_hand()).await.expect("start");
    let from = f64::from(server.world_days());
    server.ask_for_ticks(200);
    assert!(server.wait_for_ticks(200, Duration::from_secs(30)), "the ticks never ran");
    // ...and a second of the wall with no tick asked for.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let moved = (f64::from(server.world_days()) - from) / second();
    let ran = 200.0 / f64::from(settings().tick_rate_hz);
    assert!(
        (moved - ran).abs() < 0.06,
        "two hundred ticks moved the hour {moved:.2} s, where they are {ran:.2} s of the world's time"
    );
    server.stop().await;
}
