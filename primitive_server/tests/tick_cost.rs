//! **What a busy tick costs, phase by phase** -- the server's half of the
//! table an optimisation round starts from.
//!
//! ```text
//! cargo test --profile quick -p primitive_server --no-default-features \
//!     --test tick_cost -- --ignored --nocapture
//! ```
//!
//! Four players on the benchmark seed, each holding the chunks round the
//! spawn, walking slow circles so the animals notice them; water poured on
//! the ground in six places; a log set alight in the nearest wood; a herd
//! put down among them. Then the tick loop is asked for a fixed number of
//! ticks (`RunOptions::ticks_by_hand`) with `tick_split` on, and what each
//! phase cost is printed -- the same world, the same ticks, every run, so
//! a before and an after differ in the code and nothing else.
//!
//! A measurement, not an assertion: it fails only if the server stops
//! ticking. The wall time of a tick is the machine's; compare runs taken
//! as interleaved pairs on the same load.
//!
//! **Measured 2026-11-02**, `--profile quick`, a dozen other compilers on
//! the machine:
//!
//! ```text
//! [tick] 600 ticks, 0.735 ms/tick: animals 0.170 snapshots 0.133
//!   bodies 0.114 weather 0.097 ground 0.074 fires 0.065 hooks 0.028
//!   arrows 0.013 cells 0.012 grid 0.009 keepalive 0.007 items 0.006 ...
//! ```
//!
//! Under a fiftieth of the 50 ms a tick is given: the busy tick is not
//! where a slow server is, and a round of optimisation should start from
//! what a chunk costs to make, light and send instead.

use std::time::{Duration, Instant};

use primitive_server::settings::{AntiCheatSettings, ServerSettings};
use primitive_server::RunOptions;
use primitive_shared::animals::Species;
use primitive_shared::net::{read_message, write_message};
use primitive_shared::protocol::{ClientMessage, ServerMessage};
use primitive_shared::types::{ChunkPos, BLOCK_AIR, BLOCK_BURNING_LOG, BLOCK_WATER};
use primitive_shared::worldgen::WorldGen;
use tokio::sync::mpsc;

const SEED: u32 = 4242;
const PLAYERS: usize = 4;
/// Chunks held round the spawn by every player, as a square of this
/// radius: 7 x 7, which is what the tick's per-player work sees.
const HELD: i32 = 3;
/// Ticks run before the counters are read from nought: the chunks arrive,
/// the water starts, the herd spreads out.
const WARM_TICKS: u64 = 200;
/// The ticks measured: thirty seconds of the game.
const MEASURED_TICKS: u64 = 600;

fn settings() -> ServerSettings {
    ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        server_name: "tick cost".to_string(),
        world_seed: SEED,
        world_dir: String::new(),
        plugin_dir: String::new(),
        mod_dir: String::new(),
        stats_interval_secs: 0.0,
        pregenerate_radius_chunks: 0,
        // The players walk circles at a pace the harness sets, not the
        // wall; the validator has its own tests.
        anticheat: AntiCheatSettings { enabled: false, ..Default::default() },
        ..Default::default()
    }
}

/// One player: a reader that counts what arrives and hands pings to the
/// writer, and a writer that answers them and walks.
async fn join(address: String, name: String, spawn_hint: Option<(f64, f64, f64)>) -> (f64, f64, f64) {
    let (mut socket, _) =
        primitive_shared::secure::connect(&address, &primitive_shared::secure::Login::named(&name)).await.expect("connect");
    let spawn = match read_message::<_, ServerMessage>(&mut socket).await.expect("welcome") {
        ServerMessage::Welcome { spawn, .. } => spawn,
        other => panic!("expected Welcome, got {other:?}"),
    };
    let spawn = spawn_hint.unwrap_or(spawn);
    let (mut reading, mut writing) = tokio::io::split(socket);
    let (pings, mut pinged) = mpsc::unbounded_channel::<u64>();
    tokio::spawn(async move {
        while let Ok(message) = read_message::<_, ServerMessage>(&mut reading).await {
            if let ServerMessage::Ping { nonce } = message {
                if pings.send(nonce).is_err() {
                    break;
                }
            }
        }
    });
    let centre = ChunkPos::from_world(spawn.0 as f32, spawn.2 as f32);
    let mut wanted = Vec::new();
    for dz in -HELD..=HELD {
        for dx in -HELD..=HELD {
            wanted.push(ChunkPos::new(centre.x + dx, centre.z + dz));
        }
    }
    write_message(&mut writing, &ClientMessage::RequestChunks(wanted)).await.expect("ask for chunks");
    tokio::spawn(async move {
        let started = Instant::now();
        let mut sequence = 0u32;
        let phase = name.len() as f32;
        loop {
            while let Ok(nonce) = pinged.try_recv() {
                if write_message(&mut writing, &ClientMessage::Pong { nonce }).await.is_err() {
                    return;
                }
            }
            let turn = started.elapsed().as_secs_f32() * 0.4 + phase;
            sequence += 1;
            let step = ClientMessage::UpdateTransform {
                x: spawn.0 + f64::from(turn.cos() * 4.0),
                y: spawn.1,
                z: spawn.2 + f64::from(turn.sin() * 4.0),
                yaw: turn,
                pitch: 0.0,
                on_ground: true,
                sequence,
            };
            if write_message(&mut writing, &step).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    spawn
}

fn run_ticks(server: &primitive_server::Server, from: u64, n: u64) {
    server.ask_for_ticks(n as u32);
    let ran = tokio::task::block_in_place(|| server.wait_for_ticks(from + n, Duration::from_secs(600)));
    assert!(ran, "the server stopped ticking");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measurement, not an assertion -- run it explicitly, in --profile quick or --release"]
async fn what_a_busy_tick_costs_phase_by_phase() {
    let gen = WorldGen::new(SEED);
    let server = primitive_server::start(settings(), RunOptions::embedded().ticks_by_hand()).await.expect("start");
    let address = server.address().to_string();
    let spawn = join(address.clone(), "p0".to_string(), None).await;
    for i in 1..PLAYERS {
        join(address.clone(), format!("p{i}"), Some(spawn)).await;
    }
    let (sx, sz) = (spawn.0.floor() as i32, spawn.2.floor() as i32);

    // The chunks arrive and the players are in them. Made on the
    // generator's own threads, by the wall, so the ticks are asked for a
    // few at a time until the square every player holds is cached.
    let mut ticked = 0;
    let waited = Instant::now();
    while server.context().world.stats().cached_chunks < ((2 * HELD + 1) * (2 * HELD + 1)) as usize
        && waited.elapsed() < Duration::from_secs(120)
    {
        run_ticks(&server, ticked, 5);
        ticked += 5;
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    run_ticks(&server, ticked, 60 - ticked % 60);
    ticked += 60 - ticked % 60;

    // Water poured on the ground in six places round the spawn.
    for (dx, dz) in [(9, 0), (-9, 3), (0, 10), (5, -11), (-12, -7), (14, 9)] {
        let (x, z) = (sx + dx, sz + dz);
        let ground = gen.height_at(x, z);
        for y in (ground + 1)..(ground + 4) {
            if server.block_at(x, y, z) == Some(BLOCK_AIR) {
                server.place_block(x, y, z, BLOCK_WATER);
            }
        }
    }
    // A log alight in the nearest wood.
    'fire: for r in 2..40 {
        for dz in -r..=r {
            for dx in [-r, r] {
                let (x, z) = (sx + dx, sz + dz);
                let ground = gen.height_at(x, z);
                for y in (ground + 1)..(ground + 6) {
                    if server.block_at(x, y, z).is_some_and(primitive_shared::wood::is_log) {
                        server.place_block(x, y, z, BLOCK_BURNING_LOG);
                        println!("tick cost: a log set alight at ({x}, {y}, {z})");
                        break 'fire;
                    }
                }
            }
        }
    }
    // A herd among the players.
    let mut herd = 0;
    for i in 0..24 {
        let species = [Species::Deer, Species::Sheep, Species::Hare, Species::Boar][i % 4];
        let (x, z) = (sx + (i as i32 % 6) * 3 - 8, sz + (i as i32 / 6) * 3 - 6);
        let y = gen.height_at(x, z) + 1;
        if server.spawn_animal(species, (x as f32 + 0.5, y as f32, z as f32 + 0.5)).is_some() {
            herd += 1;
        }
    }
    println!("tick cost: {herd} animals put down, {PLAYERS} players at ({sx}, {sz})");

    run_ticks(&server, ticked, WARM_TICKS);
    let split = &server.context().metrics.tick_split;
    split.on.store(true, std::sync::atomic::Ordering::Relaxed);
    let wall = Instant::now();
    run_ticks(&server, ticked + WARM_TICKS, MEASURED_TICKS);
    let wall = wall.elapsed();
    split.on.store(false, std::sync::atomic::Ordering::Relaxed);

    println!("{}", split.line());
    println!(
        "tick cost: {MEASURED_TICKS} ticks in {:.0} ms of wall ({:.3} ms a tick, as fast as asked)",
        wall.as_secs_f64() * 1000.0,
        wall.as_secs_f64() * 1000.0 / MEASURED_TICKS as f64
    );
    let world = server.context().world.stats();
    println!("tick cost: {} chunks cached", world.cached_chunks);
}
