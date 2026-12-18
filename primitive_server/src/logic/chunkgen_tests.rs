//! The game's world under Bad Engine's pool (step 10a). The pool's own
//! behaviour -- asked twice and made once, nearest first, a forgotten ask
//! never made, the inline fallback, a second stop -- is tested in the
//! engine over a stand-in world (`bad_engine_server::chunkgen`'s tests),
//! where a generator that can be held still makes the order exact rather
//! than a race against the noise. What stays here is the one thing only
//! this game can say: that its [`World`] is a [`WorldCache`] the pool fills.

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
