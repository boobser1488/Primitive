use super::*;

// The first four came from the game's `types_tests.rs` with the chunk they
// test; the ids in them were the game's stone and grass, and any two do.
const ROCK: BlockId = 3;
const TURF: BlockId = 1;

#[test]
fn negative_coords_map_correctly() {
    // -1 should land in chunk -1, local index 15 (last cell), not panic
    // or wrap into chunk 0 the way naive `%` would.
    let (pos, lx, lz) = ChunkPos::from_global(-1, -1);
    assert_eq!(pos, ChunkPos::new(-1, -1));
    assert_eq!(lx, 15);
    assert_eq!(lz, 15);
}

#[test]
fn chunk_index_roundtrip() {
    let mut chunk = Chunk::flat(ChunkPos::new(0, 0), TURF);
    chunk.set(3, 0, 7, ROCK);
    assert_eq!(chunk.get(3, 0, 7), ROCK);
    assert_eq!(chunk.get(0, 0, 0), TURF);
    assert_eq!(chunk.get(0, 1, 0), AIR);
}

#[test]
fn chunk_distance_is_chebyshev() {
    assert_eq!(ChunkPos::new(0, 0).chebyshev_distance(ChunkPos::new(3, -5)), 5);
}

#[test]
fn a_chunk_at_the_end_of_the_number_line_is_far_away_rather_than_a_panic() {
    // A `ChunkPos` arrives off a socket, and the first thing done
    // with one is this subtraction. `i32::MIN` overflowed it: a
    // panic on the reader task in debug, and in release a *negative*
    // distance that sailed through the anti-cheat's range check and
    // set the generator to work on the far side of the world.
    let here = ChunkPos::new(0, 0);
    for absurd in [
        ChunkPos::new(i32::MIN, 0),
        ChunkPos::new(0, i32::MIN),
        ChunkPos::new(i32::MAX, i32::MIN),
        ChunkPos::new(i32::MIN, i32::MIN),
    ] {
        let d = here.chebyshev_distance(absurd);
        assert!(d > 0, "{absurd:?} came out {d} chunks away");
        assert_eq!(d, here.chebyshev_distance(absurd), "not symmetric in itself");
    }
    // ...and the far corner measured from the other far corner is
    // still a number, not a wrap.
    assert!(ChunkPos::new(i32::MIN, i32::MIN).chebyshev_distance(ChunkPos::new(i32::MAX, i32::MAX)) > 0);
}

/// **The index is y-major, and that is a save format.** A saved world's
/// edits are keyed by `Chunk::index`; the chunk grew taller once and every
/// old index still named the same cell only because y is the slowest axis.
/// Reordering the arithmetic for a faster loop somewhere would compile,
/// pass every round trip, and move every edit in every save.
#[test]
fn the_index_runs_x_fastest_then_z_then_y() {
    assert_eq!(Chunk::index(0, 0, 0), 0);
    assert_eq!(Chunk::index(1, 0, 0), 1);
    assert_eq!(Chunk::index(0, 0, 1), CHUNK_SIZE_X);
    assert_eq!(Chunk::index(0, 1, 0), CHUNK_SIZE_X * CHUNK_SIZE_Z);
    assert_eq!(Chunk::index(CHUNK_SIZE_X - 1, CHUNK_SIZE_Y - 1, CHUNK_SIZE_Z - 1), CHUNK_VOLUME - 1);
}

/// **A chunk goes out as runs and comes back cell for cell**, and the
/// runs are the bytes: one run of sky over one run of ground is a few
/// bytes, not 196 KB.
#[test]
fn a_chunk_travels_as_runs_and_arrives_whole() {
    let mut chunk = Chunk::flat(ChunkPos::new(-7, 3), TURF);
    chunk.set(5, 200, 5, ROCK);
    let bytes = bincode::serialize(&chunk).expect("a chunk serialises");
    assert!(bytes.len() < 128, "{} bytes for four runs", bytes.len());
    let back: Chunk = bincode::deserialize(&bytes).expect("and comes back");
    assert_eq!(back.pos, chunk.pos);
    assert_eq!(back.blocks, chunk.blocks);
}

/// **A run longer than a chunk is refused before it is allocated**: the
/// lengths are the sender's claim, and four billion cells of anything is
/// a claim that must cost the reader nothing.
#[test]
fn a_chunk_claiming_more_cells_than_a_chunk_holds_is_refused() {
    let runs: Vec<(u32, BlockId)> = vec![(u32::MAX, ROCK), (u32::MAX, ROCK)];
    let mut bytes = bincode::serialize(&ChunkPos::new(0, 0)).expect("a position serialises");
    bytes.extend(bincode::serialize(&runs).expect("runs serialise"));
    assert!(bincode::deserialize::<Chunk>(&bytes).is_err());
}

#[test]
fn the_highest_block_of_an_empty_column_is_below_the_world() {
    let mut chunk = Chunk::flat(ChunkPos::new(0, 0), AIR);
    assert_eq!(chunk.height_at(4, 4), -1);
    chunk.set(4, 77, 4, ROCK);
    assert_eq!(chunk.height_at(4, 4), 77);
    assert!(chunk.is_well_formed());
}
