use super::*;
use primitive_shared::types::BLOCK_STONE;
use primitive_shared::protocol::BlockChange;

fn change(cell: (i32, i32, i32), block: BlockId) -> BlockChange {
    BlockChange {
        global_x: cell.0,
        global_y: cell.1,
        global_z: cell.2,
        block_id: block,
    }
}

fn quads(mining: &Mining, at: Instant) -> usize {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    mining.build_settle_into(glam::Vec3::ZERO, at, &mut vertices, &mut indices);
    vertices.len()
}

/// A block settles when the server agrees, not when it is asked for.
///
/// **The client predicts no edit at all** -- the world changes on a
/// `BlockUpdate` and not before, which is what keeps the view
/// honest when the anti-cheat refuses one. An animation started on
/// the tap would play just as brightly for a block that was never
/// placed, and the once it lied would be the once it mattered.
#[test]
fn nothing_settles_until_the_server_says_the_block_is_there() {
    let now = Instant::now();
    let mut mining = Mining::new();
    let cell = (4, 5, 6);

    mining.await_placement(cell, BLOCK_STONE);
    assert_eq!(quads(&mining, now), 0, "the ask alone drew something");

    mining.confirm_placement(&change(cell, BLOCK_STONE), now);
    assert!(quads(&mining, now) > 0, "the confirmation drew nothing");
}

/// ...and the world going about its business does not.
///
/// Water spreads, fire climbs, crops grow and sand falls, and every
/// one of those turns a cell into a block. Animating all of them
/// would make a flowing river strobe. The rule is that this player
/// asked for *this* cell.
#[test]
fn a_block_appearing_somewhere_else_does_not_settle() {
    let now = Instant::now();
    let mut mining = Mining::new();
    mining.await_placement((4, 5, 6), BLOCK_STONE);

    mining.confirm_placement(&change((4, 5, 7), BLOCK_STONE), now);
    assert_eq!(quads(&mining, now), 0, "a neighbouring cell settled");

    // ...and neither does the right cell turning into the wrong
    // thing, which is what a refused edit corrected by the server
    // looks like from here.
    mining.confirm_placement(&change((4, 5, 6), BLOCK_STONE + 1), now);
    assert_eq!(quads(&mining, now), 0, "a different block settled");
}

/// It is over quickly, and it stops rather than thinning forever.
///
/// A builder lays a row as fast as they can tap. An animation that
/// outlasts the next placement stacks into a flicker across the
/// whole wall, which is the opposite of "must not get in the way of
/// building".
#[test]
fn the_settle_is_over_before_the_next_block_is_laid() {
    let start = Instant::now();
    let mut mining = Mining::new();
    mining.await_placement((0, 0, 0), BLOCK_STONE);
    mining.confirm_placement(&change((0, 0, 0), BLOCK_STONE), start);

    assert!(quads(&mining, start) > 0, "it never started");
    assert!(
        quads(&mining, start + SETTLE / 2) > 0,
        "it ended halfway through itself",
    );
    assert_eq!(
        quads(&mining, start + SETTLE),
        0,
        "it was still being drawn after it was over",
    );
    assert_eq!(
        quads(&mining, start + SETTLE * 4),
        0,
        "it came back",
    );
}

/// It closes on the block rather than opening out of it.
///
/// What happened is a thing arriving in a place. A box growing
/// outward reads as something bursting out of the ground, which is
/// a different event and not the one that occurred.
#[test]
fn the_outline_draws_in_towards_the_block_it_is_around() {
    let start = Instant::now();
    let mut mining = Mining::new();
    mining.await_placement((0, 0, 0), BLOCK_STONE);
    mining.confirm_placement(&change((0, 0, 0), BLOCK_STONE), start);

    let span = |at: Instant| {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        mining.build_settle_into(glam::Vec3::ZERO, at, &mut vertices, &mut indices);
        let xs: Vec<f32> = vertices.iter().map(|v| v.position[0]).collect();
        xs.iter().cloned().fold(f32::MIN, f32::max)
            - xs.iter().cloned().fold(f32::MAX, f32::min)
    };

    let first = span(start);
    let later = span(start + SETTLE / 2);
    assert!(
        first > later,
        "the outline grew instead of closing: {first} then {later}",
    );
    assert!(
        first > 1.0,
        "it never started outside the cell it is settling into: {first}",
    );
}
