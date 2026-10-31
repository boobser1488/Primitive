use super::*;
use primitive_shared::minigame::{self, Game, Job, Verdict};
use primitive_shared::types::{BLOCK_AIR, BLOCK_BOWL_RAW, BLOCK_CLAY, BLOCK_POTTERS_WHEEL, BLOCK_STONE};

const FLOOR: i32 = 19;
const WHEEL: (i32, i32, i32) = (2, FLOOR + 1, 2);

fn at_the_wheel() -> (Arc<Context>, Arc<players::PlayerHandle>, tokio::sync::mpsc::Receiver<players::Outgoing>) {
    let ctx = test_context(ServerSettings::default(), RunOptions::embedded());
    ctx.world.insert(ctx.world.generate(ChunkPos { x: 0, z: 0 }));
    for x in 0..5 {
        for z in 0..6 {
            for y in 0..primitive_shared::types::CHUNK_SIZE_Y as i32 {
                assert!(ctx.world.set_block(x, y, z, if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR }));
            }
        }
    }
    assert!(ctx.world.set_block(WHEEL.0, WHEEL.1, WHEEL.2, BLOCK_POTTERS_WHEEL));
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget(chunk_rx);
    let feet = (2.5, f64::from(FLOOR + 1), 4.0);
    let handle = Arc::new(players::PlayerHandle::new(
        1,
        "potter".to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        feet,
        crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, feet),
    ));
    assert_eq!(handle.state.lock().unwrap().inventory.add(BLOCK_CLAY, 8), 0);
    (ctx, handle, rx)
}

fn drain(rx: &mut tokio::sync::mpsc::Receiver<players::Outgoing>) -> Vec<ServerMessage> {
    let mut out = Vec::new();
    while let Ok(players::Outgoing::Message(message)) = rx.try_recv() {
        out.push(message);
    }
    out
}

/// The blows a player who watched the marker strikes, filtered exactly
/// as the client's screen filters them (`minigame::press_counts`).
fn watched_blows(game: Game, seed: u32) -> Vec<u32> {
    let mut presses: Vec<u32> = Vec::new();
    for step in 0..game.presses() {
        let want = minigame::target(seed, step);
        let at = step as u32 * game.step_ms() + (want / 2.0 * game.step_ms() as f32) as u32;
        if minigame::press_counts(game, presses.last().copied(), at) {
            presses.push(at);
        }
    }
    presses
}

#[test]
fn a_run_played_the_way_the_client_plays_it_is_judged_and_paid() {
    let (ctx, handle, mut rx) = at_the_wheel();
    open_station(&ctx, &handle, WHEEL);
    let opened = drain(&mut rx);
    assert!(
        opened.iter().any(|m| matches!(m, ServerMessage::StationOpen { game: Game::Wheel, .. })),
        "the wheel did not open: {opened:?}"
    );
    station_begin(&ctx, &handle, Job::Bowl);
    let seed = drain(&mut rx)
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::StationBegun { seed } => Some(seed),
            _ => None,
        })
        .expect("the run never began");
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_CLAY), 6, "the clay was not spent at the start");
    // The whole run has gone by on the server's clock, as it has by the
    // time the client hands it in.
    if let Some(seat) = handle.state.lock().unwrap().station.as_mut() {
        let (job, _, seed) = seat.run.expect("no run on the seat");
        seat.run = Some((job, Instant::now() - Duration::from_millis(u64::from(Game::Wheel.run_ms()) + 100), seed));
    }
    let presses = watched_blows(Game::Wheel, seed);
    assert_eq!(presses.len(), Game::Wheel.presses(), "the client dropped a watched blow");
    station_run(&ctx, &handle, presses);
    let answer = drain(&mut rx);
    assert!(
        answer.iter().any(|m| matches!(m, ServerMessage::StationResult { verdict: Verdict::Fine, .. })),
        "a run struck dead on every spot was not judged fine: {answer:?}"
    );
    assert!(!answer.iter().any(|m| matches!(m, ServerMessage::Error(_))), "the run was refused: {answer:?}");
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_BOWL_RAW), 2, "a fine run did not pay two bowls");
    // ...and the seat is free for the next one.
    station_begin(&ctx, &handle, Job::Bowl);
    assert!(
        drain(&mut rx).iter().any(|m| matches!(m, ServerMessage::StationBegun { .. })),
        "a second run could not begin after the first was judged"
    );
}

#[test]
fn bowls_thrown_into_a_pack_filled_during_the_run_fall_at_the_potters_feet() {
    let (ctx, handle, mut rx) = at_the_wheel();
    open_station(&ctx, &handle, WHEEL);
    station_begin(&ctx, &handle, Job::Bowl);
    let seed = drain(&mut rx)
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::StationBegun { seed } => Some(seed),
            _ => None,
        })
        .expect("the run never began");
    // Mid-run the pack fills: a heap walked over while the wheel spun.
    while handle.state.lock().unwrap().inventory.add(BLOCK_STONE, 64) == 0 {}
    if let Some(seat) = handle.state.lock().unwrap().station.as_mut() {
        let (job, _, seed) = seat.run.expect("no run on the seat");
        seat.run = Some((job, Instant::now() - Duration::from_millis(u64::from(Game::Wheel.run_ms()) + 100), seed));
    }
    station_run(&ctx, &handle, watched_blows(Game::Wheel, seed));
    let in_pack = handle.state.lock().unwrap().inventory.count(BLOCK_BOWL_RAW);
    let on_ground: u32 =
        ctx.items.lock().unwrap().iter().filter(|item| item.block == BLOCK_BOWL_RAW).map(|item| item.count).sum();
    assert_eq!(in_pack + on_ground, 2, "a fine run into a full pack paid {in_pack} in the pack and {on_ground} on the ground");
}

#[test]
fn a_run_handed_in_as_soon_as_its_last_blow_lands_is_not_ahead_of_the_server() {
    // The client hands the run in on the last blow, not at the end of the
    // last sweep: the server's clock has only got as far as that blow
    // (plus the message's flight), which is what `CLOCK_SLACK_MS` covers.
    let (ctx, handle, mut rx) = at_the_wheel();
    open_station(&ctx, &handle, WHEEL);
    station_begin(&ctx, &handle, Job::Vessel);
    let seed = drain(&mut rx)
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::StationBegun { seed } => Some(seed),
            _ => None,
        });
    // Short of sand: refused, and the clay kept.
    assert!(seed.is_none(), "a vessel began with no sand");
    assert_eq!(handle.state.lock().unwrap().inventory.count(BLOCK_CLAY), 8);
    station_begin(&ctx, &handle, Job::Jug);
    let seed = drain(&mut rx)
        .into_iter()
        .find_map(|m| match m {
            ServerMessage::StationBegun { seed } => Some(seed),
            _ => None,
        })
        .expect("the jug never began");
    let presses = watched_blows(Game::Wheel, seed);
    let last = *presses.last().unwrap();
    if let Some(seat) = handle.state.lock().unwrap().station.as_mut() {
        let (job, _, seed) = seat.run.unwrap();
        // A frame after the last blow, less a little: the client's clock
        // started a message's flight later than the server's did.
        seat.run = Some((job, Instant::now() - Duration::from_millis(u64::from(last) + 16), seed));
    }
    station_run(&ctx, &handle, presses);
    let answer = drain(&mut rx);
    assert!(
        answer.iter().any(|m| matches!(m, ServerMessage::StationResult { .. })),
        "a run handed in on its last blow was refused: {answer:?}"
    );
}
