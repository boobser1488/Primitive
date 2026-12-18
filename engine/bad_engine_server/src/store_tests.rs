//! The store over a stand-in game: terrain is a floor of block 1 at y = 0
//! (`Chunk::flat`), and what it keeps beside a chunk is a count of the writes
//! made to it while cached. The game's own `World` -- its generator, its
//! held water, its snow -- is tested in the game.

use super::*;

const FLOOR: BlockId = 1;
const STONE: BlockId = 2;
const CHEST: BlockId = 3;
const AIR: BlockId = 0;

/// The stand-in game's terrain, with the edits on it, as the game makes one.
fn generate(store: &ChunkStore<u32>, pos: ChunkPos) -> Chunk {
    let mut chunk = Chunk::flat(pos, FLOOR);
    store.overlay_onto(&mut chunk);
    chunk
}

fn cache(store: &ChunkStore<u32>, pos: ChunkPos) -> Arc<PackedChunk> {
    store.insert(generate(store, pos), |_| 0)
}

fn block(store: &ChunkStore<u32>, (x, y, z): Cell) -> Option<BlockId> {
    let (pos, lx, lz) = ChunkPos::from_global(x, z);
    store.cached(pos).map(|chunk| chunk.get(lx, y as usize, lz))
}

fn set(store: &ChunkStore<u32>, at: Cell, block: BlockId) -> bool {
    let write = Write::new(at, None, block).expect("in the world's height");
    store.write(&write, |writes: &mut u32, _| {
        *writes += 1;
    })
    .is_some()
}

fn floor_of(store: &ChunkStore<u32>, x: i32, z: i32) -> Cell {
    let (pos, lx, lz) = ChunkPos::from_global(x, z);
    let chunk = cache(store, pos);
    let y = (0..CHUNK_SIZE_Y).rev().find(|&y| chunk.get(lx, y, lz) == FLOOR).expect("a floor");
    (x, y as i32, z)
}

/// **An evicted chunk comes back with its edits on it**, byte for byte:
/// what lets the cache be a cache.
#[test]
fn an_evicted_chunk_comes_back_with_its_edits() {
    let store = ChunkStore::<u32>::new(0);
    let at = floor_of(&store, 3, 5);
    assert!(set(&store, at, STONE));
    // A shard keeps eight; walk far enough that every shard overflows.
    for i in 0..SHARD_COUNT as i32 * 12 {
        cache(&store, ChunkPos::new(100 + i, -40));
    }
    assert!(store.stats().evicted_total > 0, "nothing was evicted");
    let (pos, _, _) = ChunkPos::from_global(at.0, at.2);
    if store.cached(pos).is_some() {
        // Still cached: it was touched last; evict nothing and read it.
        assert_eq!(block(&store, at), Some(STONE));
        return;
    }
    cache(&store, pos);
    assert_eq!(block(&store, at), Some(STONE), "the edit was lost with the chunk");
}

/// **An edit that lands between generating a chunk and publishing it is in
/// the cache**: the overlay is read again under the shard's lock. A river
/// filled on a field read back as grass in one full run of two before it.
#[test]
fn an_edit_made_while_a_chunk_was_being_generated_is_not_lost() {
    let store = ChunkStore::<u32>::new(1024);
    let pos = ChunkPos::new(0, 0);
    let generated = generate(&store, pos);
    // Written now, with no chunk cached for the write to update.
    let at = (4, 3, 4);
    assert!(set(&store, at, STONE));
    store.insert(generated, |_| 0);
    assert_eq!(block(&store, at), Some(STONE));
    assert_eq!(store.take_arrivals(), vec![pos], "an edited chunk arriving is told");
    assert!(store.take_arrivals().is_empty());
}

#[test]
fn a_chunk_published_twice_keeps_the_first_and_what_was_kept_beside_it() {
    let store = ChunkStore::<u32>::new(1024);
    let pos = ChunkPos::new(2, 2);
    let first = store.insert(generate(&store, pos), |_| 7);
    let second = store.insert(generate(&store, pos), |_| panic!("built again for a chunk already cached"));
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(store.with_extra(pos, |kept| *kept), Some(7));
}

/// **A compare-and-swap writes only over what it expects**, and a write that
/// compares against a chunk nobody cached is refused rather than guessed.
#[test]
fn a_replace_writes_only_over_what_it_read() {
    let store = ChunkStore::<u32>::new(1024);
    let at = floor_of(&store, 1, 1);
    let take = Write::new(at, Some(FLOOR), CHEST).unwrap();
    assert!(store.write(&take, |_, _| ()).is_some());
    let again = Write::new(at, Some(FLOOR), AIR).unwrap();
    assert!(store.write(&again, |_, _| ()).is_none(), "a second taker of the same block won too");
    assert_eq!(block(&store, at), Some(CHEST));

    let elsewhere = Write::new((900, 3, 900), Some(FLOOR), AIR).unwrap();
    assert!(store.write(&elsewhere, |_, _| ()).is_none(), "compared against a chunk that is not there");
}

/// **All or nothing**: a two-cell thing broken from both ends at once has
/// one winner, and the loser changes neither end.
#[test]
fn a_claim_of_several_cells_is_all_or_nothing() {
    let store = ChunkStore::<u32>::new(1024);
    // Two cells in two different chunks, so in all likelihood two shards.
    let a = floor_of(&store, 15, 0);
    let b = floor_of(&store, 16, 0);
    assert!(set(&store, b, CHEST));
    let claim = [Write::new(a, Some(FLOOR), AIR).unwrap(), Write::new(b, Some(FLOOR), AIR).unwrap()];
    assert!(store.write_all(&claim, |_, _| ()).is_none(), "half a thing was claimed");
    assert_eq!(block(&store, a), Some(FLOOR), "the loser changed a cell");
    let claim = [Write::new(a, Some(FLOOR), AIR).unwrap(), Write::new(b, Some(CHEST), AIR).unwrap()];
    assert_eq!(store.write_all(&claim, |_, _| 1u8), Some(vec![1, 1]));
    assert_eq!((block(&store, a), block(&store, b)), (Some(AIR), Some(AIR)));
}

/// **A cell only compared is not an edit**: written back over itself it
/// would be, which in the game breaks a ruin chest's seal.
#[test]
fn a_cell_only_compared_is_neither_written_nor_journalled() {
    let store = ChunkStore::<u32>::new(1024);
    let kept = floor_of(&store, 2, 2);
    let taken = (kept.0 + 1, kept.1, kept.2);
    let serial = store.edit_serial();
    let claim = [Write::new(kept, Some(FLOOR), FLOOR).unwrap(), Write::new(taken, Some(FLOOR), AIR).unwrap()];
    assert_eq!(store.write_all(&claim, |writes: &mut u32, _| *writes + 1), Some(vec![0, 1]));
    let (pos, lx, lz) = ChunkPos::from_global(kept.0, kept.2);
    assert!(!store.is_edited(pos, Chunk::index(lx, kept.1 as usize, lz) as u32));
    assert_eq!(store.edit_serial(), serial + 1, "the compared cell was journalled");
}

/// **What the game keeps beside a chunk is handed to it on every write**,
/// under the same lock, and not when the chunk is not cached.
#[test]
fn a_write_hands_the_game_what_it_keeps_beside_the_chunk() {
    let store = ChunkStore::<u32>::new(1024);
    let at = floor_of(&store, 0, 0);
    let (pos, _, _) = ChunkPos::from_global(at.0, at.2);
    set(&store, at, STONE);
    set(&store, at, CHEST);
    assert_eq!(store.with_extra(pos, |writes| *writes), Some(2));
    assert_eq!(store.with_extra_mut(pos, std::mem::take), Some(2));
    assert_eq!(store.with_extra(ChunkPos::new(50, 50), |writes| *writes), None);
}

/// **The journal says whether an answer worked out from the blocks still
/// holds**: no for a box nobody wrote in, yes for one somebody did, and yes
/// when the edits since have run off its end.
#[test]
fn the_journal_tells_a_cache_whether_it_is_stale() {
    let store = ChunkStore::<u32>::new(1024);
    let at = floor_of(&store, 8, 8);
    let serial = store.edit_serial();
    assert!(!store.edited_since(serial, (0, 0, 0), (15, 255, 15)));
    set(&store, at, STONE);
    assert!(store.edited_since(serial, (0, 0, 0), (15, 255, 15)));
    assert!(!store.edited_since(serial, (100, 0, 100), (110, 255, 110)), "an edit far away made it stale");
    let serial = store.edit_serial();
    for i in 0..=RECENT_EDITS as i32 {
        set(&store, (at.0, at.1, at.2 + 1 + i % 4), STONE);
    }
    assert!(store.edited_since(serial, (100, 0, 100), (110, 255, 110)), "an answer older than the journal was not told it is stale");
}

#[test]
fn a_saved_overlay_loads_back_and_counts_as_saved_until_written() {
    let store = ChunkStore::<u32>::new(1024);
    let at = floor_of(&store, 5, 5);
    set(&store, at, CHEST);
    assert!(store.has_unsaved_changes());
    let saved: Vec<(ChunkPos, Vec<(u32, BlockId)>)> =
        store.with_edits(|edits| edits.iter().map(|(&pos, cells)| (pos, cells.iter().map(|(&i, &b)| (i, b)).collect())).collect());
    store.mark_saved();
    assert!(!store.has_unsaved_changes());

    let back = ChunkStore::<u32>::new(1024);
    assert_eq!(back.load_edits(saved), 1);
    assert!(!back.has_unsaved_changes(), "a load is not an unsaved change");
    cache(&back, ChunkPos::from_global(at.0, at.2).0);
    assert_eq!(block(&back, at), Some(CHEST));
    assert_eq!(back.edits_in(ChunkPos::from_global(at.0, at.2).0), vec![(at, CHEST)]);
}

#[test]
fn a_cell_and_its_flat_index_name_each_other() {
    for at in [(0, 0, 0), (-1, 7, -1), (17, 200, -33), (CHUNK_SIZE_X as i32 - 1, 3, 2)] {
        let write = Write::new(at, None, STONE).unwrap();
        assert_eq!(cell_of(write.pos, write.index), at);
    }
    assert!(Write::new((0, -1, 0), None, STONE).is_none());
    assert!(Write::new((0, CHUNK_SIZE_Y as i32, 0), None, STONE).is_none());
}
