use super::*;
use primitive_shared::worldgen::Preset;

fn world() -> Arc<World> {
    Arc::new(World::with_preset(4242, Preset::Normal, 4096))
}

/// Wait until `f` is true or the deadline passes. Generation is
/// asynchronous by construction, so every assertion about it is an
/// assertion about what happens *eventually*.
fn eventually(mut f: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::time::Instant::now() < deadline {
        if f() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    false
}

#[test]
fn a_requested_chunk_turns_up_in_the_world() {
    let world = world();
    let service = ChunkService::start(Arc::clone(&world), 2);
    let pos = ChunkPos::new(3, -4);
    assert!(world.cached(pos).is_none());
    service.request(pos, 0);
    assert!(
        eventually(|| world.cached(pos).is_some()),
        "the chunk was never generated"
    );
    service.stop();
}

#[test]
fn asking_twice_generates_once() {
    // The dedup that the old per-player pump did not have: two
    // players standing in the same valley asked for the same
    // terrain and both machines' worth of noise got run.
    let world = world();
    let service = ChunkService::start(Arc::clone(&world), 1);
    let positions: Vec<ChunkPos> = (0..24).map(|n| ChunkPos::new(n, 0)).collect();
    for _ in 0..4 {
        service.request_many(positions.iter().map(|&p| (p, 0)));
    }
    assert!(eventually(|| positions
        .iter()
        .all(|&p| world.cached(p).is_some())));
    service.stop();
    let stats = service.stats();
    assert_eq!(
        stats.generated, 24,
        "24 chunks asked for four times were generated {} times",
        stats.generated
    );
    assert!(stats.deduplicated >= 72, "{stats:?}");
}

#[test]
fn the_nearest_chunk_is_generated_first() {
    // One worker, so the order is observable at all. The far chunks
    // are queued first and the near one last, which is the case
    // that a plain FIFO gets wrong.
    let world = world();
    let service = ChunkService::start(Arc::clone(&world), 1);
    let mut wanted: Vec<(ChunkPos, i64)> = (2..40)
        .map(|n| (ChunkPos::new(n, 7), (n * n) as i64))
        .collect();
    wanted.push((ChunkPos::new(0, 7), 0));
    service.request_many(wanted);
    let near = ChunkPos::new(0, 7);
    let far = ChunkPos::new(39, 7);
    assert!(eventually(|| world.cached(near).is_some()));
    assert!(
        world.cached(far).is_none(),
        "the horizon was generated before the ground underfoot"
    );
    service.stop();
}

#[test]
fn a_service_with_no_threads_still_answers() {
    // The fallback path. A machine that refuses threads must still
    // produce a world, slowly, rather than none at all.
    let world = world();
    let service = ChunkService::start(Arc::clone(&world), 1);
    service.stop(); // now it has no workers
    let pos = ChunkPos::new(-9, 9);
    assert!(service.take(pos).is_some());
    assert!(world.cached(pos).is_some());
}

#[test]
fn stopping_twice_is_harmless() {
    let service = ChunkService::start(world(), 2);
    service.stop();
    service.stop();
}
