//! The pool over a stand-in world: flat chunks, every one made written
//! down in order, and a generator that can be held still so the order is
//! read exactly rather than raced against.

use super::*;
use std::time::{Duration, Instant};

/// A world of flat chunks that remembers what it made, in order.
#[derive(Default)]
struct Flat {
    chunks: Mutex<HashMap<ChunkPos, Arc<PackedChunk>>>,
    made: Mutex<Vec<ChunkPos>>,
    /// While true, `generate` waits: the one worker is held on its first
    /// chunk while the test queues the rest.
    held: Mutex<bool>,
    let_go: Condvar,
}

impl Flat {
    fn held() -> Arc<Self> {
        let world = Self::default();
        *world.held.lock().unwrap() = true;
        Arc::new(world)
    }

    fn release(&self) {
        *self.held.lock().unwrap() = false;
        self.let_go.notify_all();
    }

    fn made(&self) -> Vec<ChunkPos> {
        self.made.lock().unwrap().clone()
    }
}

impl WorldCache for Flat {
    fn cached(&self, pos: ChunkPos) -> Option<Arc<PackedChunk>> {
        self.chunks.lock().unwrap().get(&pos).cloned()
    }

    fn generate(&self, pos: ChunkPos) -> Chunk {
        let mut held = self.held.lock().unwrap();
        while *held {
            held = self.let_go.wait(held).unwrap();
        }
        drop(held);
        self.made.lock().unwrap().push(pos);
        Chunk::flat(pos, 1)
    }

    fn insert(&self, chunk: Chunk) -> Arc<PackedChunk> {
        let pos = chunk.pos;
        let packed = Arc::new(PackedChunk::pack(&chunk));
        Arc::clone(self.chunks.lock().unwrap().entry(pos).or_insert(packed))
    }
}

/// Waits until `f` is true or twenty seconds pass. The pool is
/// asynchronous by construction; the cap is what turns a broken pool into
/// a failure rather than a hang.
fn eventually(mut f: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

/// Holds the one worker on a chunk of its own, far off, so everything
/// queued after it waits in the queue until [`Flat::release`].
fn one_worker_held_on(world: &Arc<Flat>) -> Arc<ChunkService<Flat>> {
    let service = ChunkService::start(Arc::clone(world), 1);
    service.request(ChunkPos::new(1000, 1000), 0);
    assert!(eventually(|| service.stats().in_flight == 1), "the worker never took its first chunk");
    service
}

#[test]
fn asking_twice_generates_once() {
    // The dedup that the old per-player pump did not have: two players
    // standing in the same valley asked for the same terrain and both
    // machines' worth of noise got run.
    let world = Arc::new(Flat::default());
    let service = ChunkService::start(Arc::clone(&world), 1);
    let positions: Vec<ChunkPos> = (0..24).map(|n| ChunkPos::new(n, 0)).collect();
    for _ in 0..4 {
        service.request_many(positions.iter().map(|&p| (p, 0)));
    }
    assert!(eventually(|| positions.iter().all(|&p| world.cached(p).is_some())));
    service.stop();
    let stats = service.stats();
    assert_eq!(stats.generated, 24, "24 chunks asked for four times were generated {} times", stats.generated);
    assert_eq!(world.made().len(), 24);
    assert!(stats.deduplicated >= 72, "{stats:?}");
}

#[test]
fn the_nearest_chunk_is_generated_first() {
    // The far chunks are queued first and the near one last, which is the
    // case a plain FIFO gets wrong.
    let world = Flat::held();
    let service = one_worker_held_on(&world);
    let mut wanted: Vec<(ChunkPos, i64)> = (2..40).map(|n| (ChunkPos::new(n, 7), (n * n) as i64)).collect();
    wanted.push((ChunkPos::new(0, 7), 0));
    service.request_many(wanted);
    world.release();
    let far = ChunkPos::new(39, 7);
    assert!(eventually(|| world.cached(far).is_some()));
    let made = world.made();
    assert_eq!(made[1], ChunkPos::new(0, 7), "the horizon was generated before the ground underfoot: {made:?}");
    assert_eq!(made.last(), Some(&far), "the furthest chunk was not the last: {made:?}");
    service.stop();
}

#[test]
fn a_nearer_ask_moves_a_queued_chunk_up() {
    // A player who teleported found the chunks round where they had stood
    // made before the ones under their feet: the queue kept the distance
    // a chunk was first asked at.
    let world = Flat::held();
    let service = one_worker_held_on(&world);
    let late = ChunkPos::new(9, 9);
    service.request(late, 81);
    service.request_many((1..5).map(|n| (ChunkPos::new(n, 0), 4)));
    service.request(late, 0);
    world.release();
    assert!(eventually(|| world.made().len() == 6));
    assert_eq!(world.made()[1], late, "{:?}", world.made());
    service.stop();
}

#[test]
fn a_chunk_nobody_wants_any_more_is_never_made() {
    let world = Flat::held();
    let service = one_worker_held_on(&world);
    let walked_away = ChunkPos::new(5, 5);
    let still_wanted = ChunkPos::new(6, 6);
    service.request(walked_away, 1);
    service.request(still_wanted, 2);
    service.forget(walked_away);
    world.release();
    assert!(eventually(|| world.cached(still_wanted).is_some()));
    assert!(!world.made().contains(&walked_away), "a forgotten ask was made anyway: {:?}", world.made());
    service.stop();
}

#[test]
fn a_service_with_no_threads_still_answers() {
    // The fallback path. A machine that refuses threads must still produce
    // a world, slowly, rather than none at all.
    let world = Arc::new(Flat::default());
    let service = ChunkService::start(Arc::clone(&world), 1);
    service.stop(); // now it has no workers
    let pos = ChunkPos::new(-9, 9);
    assert!(service.take(pos).is_some());
    assert!(world.cached(pos).is_some());
}

#[test]
fn stopping_twice_is_harmless() {
    let service = ChunkService::start(Arc::new(Flat::default()), 2);
    service.stop();
    service.stop();
}
