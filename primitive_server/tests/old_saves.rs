//! **A world saved while the world was 256 blocks tall opens in one 384
//! tall as the world it was.**
//!
//! The fixture under `fixtures/world_1_5` is a real save, written by a 1.5
//! build (a landforms world, seed 1830517123, September 2026): its
//! `edits.bin`, its `players.bin`, its clock and its `world.toml`, byte for
//! byte. Nothing in it was made for this test, which is the point -- a
//! hand-built file would only prove that the test agrees with itself.
//!
//! Why it can work at all: a save is edits keyed by `Chunk::index`, which
//! is laid out y-first, so an index names the same (x, y, z) whatever the
//! column's height. These tests hold that, and hold the ground under the
//! edits to the ground the old world had (`landforms_tests` holds every
//! cell of it to the old prints).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use primitive_server::logic::profiles::Profiles;
use primitive_server::logic::world::World;
use primitive_shared::types::{BlockId, ChunkPos, BLOCK_AIR, CHUNK_SIZE_Y, FORMER_WORLD_HEIGHT};
use primitive_shared::worldgen::{Preset, Scale, Zone};

/// The fixture's seed, from its `world.toml`.
const SEED: u32 = 1_830_517_123;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/world_1_5")
}

/// `edits.bin` as 1.5 wrote it, read here by its own layout rather than by
/// the server's reader -- so a change to the reader that misread old files
/// would be caught, not agreed with.
#[derive(serde::Deserialize)]
struct OldSave {
    version: u32,
    seed: u32,
    edits: Vec<(ChunkPos, Vec<(u32, BlockId)>)>,
}

/// Every edit in the file, at the cell 1.5 meant: its index undone by the
/// layout of a chunk sixteen across and 256 tall, written out here rather
/// than taken from `Chunk::index`.
fn edits_as_written() -> BTreeSet<((i32, i32, i32), BlockId)> {
    let bytes = std::fs::read(fixture().join("edits.bin")).expect("the fixture's edits");
    let save: OldSave = bincode::deserialize(&bytes).expect("a 1.5 edits.bin");
    assert_eq!((save.version, save.seed), (1, SEED), "not the fixture this test was written for");
    let mut cells = BTreeSet::new();
    for (pos, blocks) in save.edits {
        for (index, block) in blocks {
            let (x, z, y) = (index % 16, index / 16 % 16, index / 256);
            assert!(y < 256, "a 1.5 save with a cell at y {y}");
            cells.insert(((pos.x * 16 + x as i32, y as i32, pos.z * 16 + z as i32), block));
        }
    }
    cells
}

fn old_world() -> World {
    World::with_scale(SEED, Preset::Normal, Zone::Temperate, Scale::Landforms, 4096)
}

#[test]
fn every_edit_of_a_world_saved_256_tall_loads_into_the_cell_it_named() {
    let written = edits_as_written();
    assert!(written.len() > 500, "only {} edits in the fixture", written.len());
    let world = old_world();
    let loaded = world.load(&fixture()).expect("a 1.5 save loads");
    assert_eq!(loaded, written.len(), "edits were dropped or invented on the way in");

    let chunks: BTreeSet<(i32, i32)> =
        written.iter().map(|&((x, _, z), _)| (x.div_euclid(16), z.div_euclid(16))).collect();
    let mut read_back = BTreeSet::new();
    for &(cx, cz) in &chunks {
        let pos = ChunkPos::new(cx, cz);
        read_back.extend(world.edits_in(pos));
        // ...and the chunk the player walks into has them where they were,
        // and nothing over the old top of the world.
        let chunk = world.generate(pos);
        for &((gx, gy, gz), block) in written.iter().filter(|&&((x, _, z), _)| (x.div_euclid(16), z.div_euclid(16)) == (cx, cz)) {
            let (lx, lz) = (gx.rem_euclid(16) as usize, gz.rem_euclid(16) as usize);
            assert_eq!(chunk.get(lx, gy as usize, lz), block, "the edit at {gx},{gy},{gz} is not in its chunk");
        }
        for y in FORMER_WORLD_HEIGHT..CHUNK_SIZE_Y {
            for z in 0..16 {
                for x in 0..16 {
                    assert_eq!(chunk.get(x, y, z), BLOCK_AIR, "{pos:?} has a block at {x},{y},{z}, over the old top");
                }
            }
        }
    }
    assert_eq!(read_back, written, "the edits came back at other cells");
}

#[test]
fn a_world_saved_256_tall_and_saved_again_says_the_same_edits() {
    // The same edits, in the same format, at the same indices -- read back
    // by 1.5's own layout. Not the same bytes: `World::save` sorts the
    // cells of a chunk but writes the chunks in the order its map holds
    // them, which no two processes share.
    let world = old_world();
    world.load(&fixture()).expect("a 1.5 save loads");
    let out = std::env::temp_dir().join(format!("primitive-old-save-{}", std::process::id()));
    world.save(&out).expect("the world saves");
    let read = |path: &Path| {
        let save: OldSave = bincode::deserialize(&std::fs::read(path).expect("an edits.bin")).expect("1.5's layout");
        let mut edits = save.edits;
        edits.sort_by_key(|(pos, _)| (pos.x, pos.z));
        (save.version, save.seed, edits.into_iter().map(|(pos, cells)| ((pos.x, pos.z), cells)).collect::<Vec<_>>())
    };
    let again = read(&out.join("edits.bin"));
    let _ = std::fs::remove_dir_all(&out);
    assert!(again == read(&fixture().join("edits.bin")), "a 1.5 world saved again is not the world it was");
}

#[test]
fn the_players_of_a_world_saved_256_tall_come_back_where_they_stood() {
    let mut profiles = Profiles::new();
    let count = profiles.load(&fixture()).expect("a 1.5 players.bin loads");
    assert!(count >= 1, "the fixture's player was not read");
    assert!(!profiles.is_unreadable());
    for profile in profiles.all() {
        let (x, y, z) = profile.position;
        assert!(x.is_finite() && y.is_finite() && z.is_finite(), "{} came back at {:?}", profile.username, profile.position);
        assert!(y > 0.0 && y < FORMER_WORLD_HEIGHT as f64, "{} came back at y {y}", profile.username);
        // Standing on ground: the old world's ground is where it was, so a
        // player saved on it is still on it, not in it or over a drop.
        let world = old_world();
        world.load(&fixture()).expect("a 1.5 save loads");
        let (gx, gz) = (x.floor() as i32, z.floor() as i32);
        let ground = world.height_at(gx, gz);
        assert!((y - f64::from(ground)).abs() < 40.0, "{} stood at y {y} over ground at {ground}", profile.username);
    }
}
