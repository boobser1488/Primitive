use super::*;

/// A pool with no textures configured: every layer resolves to 0,
/// which is fine -- these tests are about the pipeline, not pixels.
fn test_layers() -> FaceLayers {
    crate::engine::texture::FaceLayers::empty_for_test()
}

/// Polls until a result arrives, since the workers are real threads.
fn wait_for_one(mesher: &mut Mesher) -> Finished {
    for _ in 0..400 {
        mesher.drain(ChunkPos::new(0, 0));
        if let Some(first) = mesher.take_pending() {
            return first;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("worker never returned a result");
}

#[test]
fn a_submitted_chunk_comes_back_meshed() {
    let mut mesher = Mesher::new(test_layers(), 2);
    let cache = mesher.take_cache();
    mesher.submit(ChunkPos::new(0, 0), 1, 0, crate::engine::lod::Quality::Normal, cache);
    assert_eq!(mesher.in_flight(), 1);

    match wait_for_one(&mut mesher) {
        Finished::Mesh { pos, version, .. } => {
            assert_eq!(pos, ChunkPos::new(0, 0));
            assert_eq!(version, 1, "the version must come back with the result");
        }
        Finished::Light { .. } => panic!("expected a mesh result"),
    }
    assert_eq!(mesher.in_flight(), 0);
}

#[test]
fn lighting_runs_on_the_workers_too() {
    use primitive_shared::types::{Chunk, BLOCK_STONE, CHUNK_VOLUME};

    let mut mesher = Mesher::new(test_layers(), 2);
    let mut blocks = vec![primitive_shared::types::BLOCK_AIR; CHUNK_VOLUME];
    // A floor, so the result isn't trivially uniform.
    for cell in blocks.iter_mut().take(16 * 16) {
        *cell = BLOCK_STONE;
    }
    let chunk = Arc::new(PackedChunk::from(Chunk {
        pos: ChunkPos::new(2, 3),
        blocks,
    }));
    mesher.submit_lighting(ChunkPos::new(2, 3), chunk);
    assert_eq!(mesher.lighting_in_flight(), 1);

    match wait_for_one(&mut mesher) {
        Finished::Light { pos, data } => {
            assert_eq!(pos, ChunkPos::new(2, 3));
            let data = data.to_vec();
            assert_eq!(data.len(), CHUNK_VOLUME);
            assert!(
                data.iter().any(|cell| cell & 0x0F > 0),
                "open sky above the floor should be lit"
            );
        }
        Finished::Mesh { .. } => panic!("expected a lighting result"),
    }
    assert_eq!(mesher.lighting_in_flight(), 0);
}

#[test]
fn buffers_are_recycled_rather_than_reallocated() {
    let mut mesher = Mesher::new(test_layers(), 2);
    let cache = mesher.take_cache();
    mesher.submit(ChunkPos::new(1, 1), 1, 0, crate::engine::lod::Quality::Normal, cache);

    match wait_for_one(&mut mesher) {
        Finished::Mesh { cache, buffers, .. } => mesher.recycle(cache, buffers),
        Finished::Light { .. } => panic!("expected a mesh result"),
    }

    assert_eq!(mesher.cache_pool.len(), 1, "cache should return to the pool");
    assert_eq!(mesher.buffer_pool.len(), 1, "buffers should return too");

    let reused = mesher.take_cache();
    assert!(mesher.cache_pool.is_empty());
    drop(reused);
}

#[test]
fn draining_does_not_block_when_nothing_is_ready() {
    let mut mesher = Mesher::new(test_layers(), 2);
    mesher.drain(ChunkPos::new(0, 0));
    assert_eq!(mesher.pending_count(), 0);
    assert!(mesher.take_pending().is_none());
}

#[test]
fn what_the_player_is_standing_in_lands_before_the_horizon_does() {
    // **The reason budgeting this phase does not make breaking a
    // block feel slow.** A burst of streaming can leave forty
    // results waiting, and the frame lands as many as it has time
    // for. If the order were whichever worker finished first, the
    // chunk the player just edited could sit behind all forty --
    // so the hole they mined would stay on screen for as long as
    // the horizon took to arrive.
    let mut mesher = Mesher::new(test_layers(), 2);
    // Straight onto the queue, in the worst possible order: the
    // furthest first.
    let dark = || Box::new(PackedLight::pack(&[0; primitive_shared::types::CHUNK_VOLUME]));
    for far in [40, 20, 5, 1] {
        mesher.pending.push_back(Finished::Light {
            pos: ChunkPos::new(far, 0),
            data: dark(),
        });
    }
    // Nothing new on the channel, but the queue is long enough to
    // be worth ordering.
    mesher.drain(ChunkPos::new(0, 0));
    // A drain that received nothing does not reorder -- there is
    // nothing new to place. Push one more and it does.
    mesher.pending.push_back(Finished::Light {
        pos: ChunkPos::new(60, 0),
        data: dark(),
    });
    mesher.reorder_pending(ChunkPos::new(0, 0));

    let order: Vec<i32> = std::iter::from_fn(|| mesher.take_pending())
        .map(|f| match f {
            Finished::Mesh { pos, .. } | Finished::Light { pos, .. } => pos.x,
        })
        .collect();
    assert_eq!(order, vec![1, 5, 20, 40, 60]);
}

#[test]
fn the_pool_uses_the_machine_when_left_to_decide() {
    // 0 means "auto": every core but one, and never zero threads.
    let auto = Mesher::new(test_layers(), 0);
    let expected = std::thread::available_parallelism()
        .map(|n| n.get().saturating_sub(1).max(1))
        .unwrap_or(1);
    assert_eq!(auto.workers(), expected);
    assert!(auto.workers() >= 1);
}

#[test]
fn an_explicit_thread_count_is_honoured_and_clamped() {
    assert_eq!(Mesher::new(test_layers(), 3).workers(), 3);
    // Nonsense values must not spawn thousands of threads.
    assert!(Mesher::new(test_layers(), 10_000).workers() <= 64);
}
