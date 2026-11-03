use super::*;
use primitive_shared::trail::MarkKind;
use primitive_shared::types::{
    Chunk, BLOCK_AIR, BLOCK_LEAVES, BLOCK_LOG, BLOCK_PLANKS, BLOCK_TALL_GRASS, BLOCK_WATER,
    CHUNK_SIZE_Y, CHUNK_VOLUME,
};

fn empty_chunk() -> Chunk {
    Chunk {
        pos: ChunkPos::new(0, 0),
        blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
    }
}

/// A chunk of stone up to `ground`, with whatever the test puts on it.
fn chunk_with(ground: usize, top: impl Fn(usize, usize) -> Vec<BlockId>) -> PackedChunk {
    let mut chunk = empty_chunk();
    for lz in 0..SIDE {
        for lx in 0..SIDE {
            for y in 0..ground {
                chunk.set(lx, y, lz, BLOCK_STONE);
            }
            for (above, block) in top(lx, lz).into_iter().enumerate() {
                chunk.set(lx, ground + above, lz, block);
            }
        }
    }
    PackedChunk::pack(&chunk)
}

#[test]
fn the_map_colours_a_column_by_what_is_on_top_of_it() {
    let chunk = chunk_with(60, |lx, _| match lx {
        0 => vec![BLOCK_GRASS],
        1 => vec![BLOCK_SAND, BLOCK_WATER, BLOCK_WATER],
        2 => vec![BLOCK_DIRT, BLOCK_LOG, BLOCK_LOG, BLOCK_LEAVES],
        3 => vec![BLOCK_PLANKS],
        _ => vec![],
    });
    let tile = survey(&chunk);
    assert_eq!(tile.at(0, 5), (Ground::Grass, 60));
    assert_eq!(tile.at(1, 5), (Ground::Water, 62), "a lake was drawn as its bed");
    assert_eq!(tile.at(2, 5), (Ground::Forest, 63), "a tree was drawn as the soil under it");
    assert_eq!(tile.at(3, 5), (Ground::Built, 60));
    assert_eq!(tile.at(4, 5), (Ground::Rock, 59));
}

#[test]
fn a_tuft_of_grass_is_seen_through_to_the_meadow_under_it() {
    let chunk = chunk_with(40, |_, _| vec![BLOCK_GRASS, BLOCK_TALL_GRASS]);
    assert_eq!(survey(&chunk).at(7, 7), (Ground::Grass, 40));
}

#[test]
fn land_nobody_has_been_near_is_blank() {
    let mut map = ExploredMap::new();
    assert_eq!(map.at(0, 0), None);
    map.insert(ChunkPos::new(0, 0), Tile::uniform(Ground::Grass, 64));
    map.pretend_walked(Vec::new());
    assert_eq!(map.at(15, 15), Some((Ground::Grass, 64)));
    assert_eq!(map.at(16, 0), None, "the next chunk over was drawn without being seen");
    assert_eq!(map.at(-1, 0), None, "the chunk to the west was drawn without being seen");
}

#[test]
fn a_column_with_nothing_to_land_on_stays_unseen() {
    let chunk = PackedChunk::pack(&empty_chunk());
    let mut map = ExploredMap::new();
    map.insert(ChunkPos::new(0, 0), survey(&chunk));
    assert_eq!(map.at(3, 3), None);
}

#[test]
fn every_block_in_the_game_is_either_seen_through_or_given_a_ground() {
    // `Unseen` is what the map draws for "never streamed", and a block
    // that classified as it would punch a hole in the land.
    for &(id, name) in primitive_shared::types::ALL_BLOCK_IDS {
        assert_ne!(Ground::of(id), Some(Ground::Unseen), "{name} is drawn as a hole");
    }
}

#[test]
fn the_cache_comes_back_from_disk_exactly_as_it_went() {
    let dir = std::env::temp_dir().join(format!("primitive-map-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("explored.map");

    let mut map = ExploredMap::open(path.clone());
    let mut tile = Tile::uniform(Ground::Forest, 70);
    tile.set(3, 9, Ground::Water, 61);
    map.insert(ChunkPos::new(-4, 12), tile);
    map.insert(ChunkPos::new(7, -1), Tile::uniform(Ground::Snow, 140));
    assert!(map.save().expect("save"), "a changed map was not written");
    assert!(!map.save().expect("save"), "an unchanged map was written again");

    let mut back = ExploredMap::open(path);
    // The walk is the server's and is not in this file; the tiles are.
    back.pretend_walked(Vec::new());
    assert_eq!(back.surveyed(), 2);
    assert_eq!(back.at(-4 * 16 + 3, 12 * 16 + 9), Some((Ground::Water, 61)));
    assert_eq!(back.at(-4 * 16, 12 * 16), Some((Ground::Forest, 70)));
    assert_eq!(back.at(7 * 16 + 1, -1), Some((Ground::Snow, 140)));
    assert_eq!(back.to_bytes(), map.to_bytes());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cairn_stands_on_the_ground_it_is_drawn_over() {
    // A cairn is a mark on the paper, not a patch of building: the
    // survey walks past it to the meadow underneath, so a line of them
    // does not read as a row of huts.
    let chunk = chunk_with(60, |lx, lz| match (lx, lz) {
        (5, 9) => vec![BLOCK_GRASS, BLOCK_CAIRN],
        (6, 9) => vec![BLOCK_GRASS, BLOCK_BLAZE],
        _ => vec![BLOCK_GRASS],
    });
    let tile = survey(&chunk);
    assert_eq!(tile.at(5, 9), (Ground::Grass, 60), "the cairn hid the meadow it stands on");
    assert_eq!(tile.at(6, 9), (Ground::Grass, 60), "the blaze hid the meadow it stands on");
}

#[test]
fn a_summit_over_the_old_top_of_the_world_is_still_higher_than_its_shoulder_on_the_map() {
    // Clamped to a byte, everything over 255 was one height: a peak was
    // a table and its slopes went dark. See `height_byte`.
    let chunk = chunk_with(300, |lx, _| if lx == 0 { vec![BLOCK_STONE; 40] } else { vec![BLOCK_STONE] });
    let tile = survey(&chunk);
    let (summit, shoulder) = (tile.at(0, 0).1, tile.at(1, 0).1);
    assert!(summit > shoulder, "a summit at 339 and a shoulder at 300 read {summit} and {shoulder}");
    assert!((byte_height(summit) - 339.0).abs() <= 2.0, "339 reads back as {}", byte_height(summit));
    for y in 0..CHUNK_SIZE_Y as i32 {
        assert!((byte_height(height_byte(y)) - y as f32).abs() <= 2.0, "{y} reads back as {}", byte_height(height_byte(y)));
        assert!(height_byte(y + 1) >= height_byte(y), "the bytes fall at {y}");
    }
}

#[test]
fn a_map_file_from_a_world_256_tall_reads_its_heights_as_they_were() {
    // Its bytes are heights, and a format 4 byte over 192 is not.
    let mut map = ExploredMap::new();
    map.insert(ChunkPos::new(0, 0), Tile::uniform(Ground::Rock, 240));
    let mut bytes = map.to_bytes();
    // A format 3 file wrote the height itself.
    let start = 12 + 8 + COLUMNS;
    bytes[start..start + COLUMNS].fill(240);
    bytes[4..8].copy_from_slice(&3u32.to_le_bytes());
    let tiles = ExploredMap::from_bytes(&bytes).expect("a format 3 map was refused");
    let (_, height) = tiles[&ChunkPos::new(0, 0)].at(3, 3);
    assert!((byte_height(height) - 240.0).abs() <= 2.0, "a ridge at 240 reads back as {}", byte_height(height));
}

#[test]
fn a_map_file_from_before_the_marks_moved_to_the_server_still_opens() {
    // Its tiles are what the file is for, and they are the thing that
    // took hours to make. See `FORMAT`.
    let mut map = ExploredMap::new();
    map.insert(ChunkPos::new(1, 2), Tile::uniform(Ground::Grass, 64));
    let tiles_only = map.to_bytes();
    for (format, trailer) in [(1u32, Vec::new()), (2, 0u32.to_le_bytes().to_vec())] {
        let mut bytes = tiles_only.clone();
        bytes[4..8].copy_from_slice(&format.to_le_bytes());
        bytes.extend_from_slice(&trailer);
        let tiles = ExploredMap::from_bytes(&bytes).unwrap_or_else(|| panic!("a format {format} map was refused"));
        assert_eq!(tiles.len(), 1);
    }
}

#[test]
fn a_mark_whose_cairn_is_gone_is_reported_once_and_a_standing_one_is_not() {
    let mut map = ExploredMap::new();
    map.insert(ChunkPos::new(0, 0), Tile::uniform(Ground::Grass, 64));
    map.pretend_walked(vec![
        Mark { at: (1, 65, 1), kind: MarkKind::Cairn, name: String::new() },
        Mark { at: (8, 65, 8), kind: MarkKind::Cairn, name: "home".into() },
        Mark { at: (40, 70, 40), kind: MarkKind::Blaze, name: "far".into() },
    ]);
    map.forget_fallen(ChunkPos::new(0, 0), |at| at == (8, 65, 8));
    assert_eq!(map.take_lost_marks(), vec![(1, 65, 1)], "the standing cairn was reported gone");
    assert_eq!(map.mark_name((1, 65, 1)), None, "the map went on drawing a heap that is not there");
    assert_eq!(map.mark_name((8, 65, 8)), Some("home"), "the standing cairn lost its name");
    // Drained, and rubbed out: a cairn taken apart is told to the
    // server once, not once a frame for the rest of the session.
    map.forget_fallen(ChunkPos::new(0, 0), |at| at == (8, 65, 8));
    assert!(map.take_lost_marks().is_empty());
    // A mark in another chunk is not this chunk's to look at.
    map.forget_fallen(ChunkPos::new(0, 0), |_| false);
    assert_eq!(map.take_lost_marks(), vec![(8, 65, 8)]);
    assert_eq!(map.mark_name((40, 70, 40)), Some("far"), "a far mark was rubbed out from here");
}

#[test]
fn the_map_draws_only_what_the_player_walked_to() {
    // The whole of what the trail is for: a chunk this client was sent
    // is not a chunk this player has been to.
    let mut map = ExploredMap::new();
    map.insert(ChunkPos::new(0, 0), Tile::uniform(Ground::Grass, 64));
    map.insert(ChunkPos::new(4, 0), Tile::uniform(Ground::Sand, 64));
    assert_eq!(map.at(8, 8), None, "a streamed chunk was drawn before anybody walked there");
    map.trail_arrived(vec![primitive_shared::trail::cell_of(8, 8)], Vec::new(), true);
    assert_eq!(map.at(8, 8), Some((Ground::Grass, 64)));
    assert_eq!(map.at(4 * 16, 0), None, "the far chunk came with the near one");
}

#[test]
fn a_damaged_file_is_a_blank_map_rather_than_a_world_that_will_not_open() {
    let mut bytes = {
        let mut map = ExploredMap::new();
        map.insert(ChunkPos::new(1, 1), Tile::uniform(Ground::Sand, 64));
        map.to_bytes()
    };
    bytes.truncate(bytes.len() - 7);
    assert!(ExploredMap::from_bytes(&bytes).is_none(), "a truncated map was read");
    assert!(ExploredMap::from_bytes(b"not a map at all").is_none());
}

#[test]
fn seeing_a_chunk_again_unchanged_rebuilds_nothing() {
    let mut map = ExploredMap::new();
    map.insert(ChunkPos::new(0, 0), Tile::uniform(Ground::Grass, 64));
    let revision = map.revision();
    map.insert(ChunkPos::new(0, 0), Tile::uniform(Ground::Grass, 64));
    assert_eq!(map.revision(), revision);
}

#[test]
fn a_chunk_queued_twice_is_surveyed_once() {
    let mut map = ExploredMap::new();
    map.note_chunk(ChunkPos::new(2, 2));
    map.note_edit(2 * 16 + 5, 2 * 16 + 5);
    assert_eq!(map.pending(), 1);
}

#[test]
fn a_server_map_is_filed_somewhere_a_file_name_can_be() {
    let path = cache_for_server("Play.Example.org:25565", 42, "Кто/то");
    let name = path.file_name().and_then(|n| n.to_str()).expect("a name");
    assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)), "{name}");
    assert_ne!(
        cache_for_server("host:1", 1, "a"),
        cache_for_server("host:1", 2, "a"),
        "a reset server shared its old map"
    );
}

#[test]
fn a_survey_is_cheap_enough_to_run_during_streaming() {
    // **The measurement the budget rests on.** Real terrain: the
    // generator's own chunks, a patch of them, surveyed and timed.
    // Printed rather than asserted tightly, because a debug build is
    // ten times a release one; the bound is generous enough to hold in
    // debug and to fail if a survey ever becomes a full scan of the
    // chunk's volume.
    let generator = primitive_shared::worldgen::WorldGen::with_preset(
        4242,
        primitive_shared::worldgen::Preset::Normal,
    );
    let chunks: Vec<PackedChunk> = (0..4)
        .flat_map(|x| (0..4).map(move |z| ChunkPos::new(x, z)))
        .map(|pos| PackedChunk::pack(&generator.generate_chunk(pos)))
        .collect();
    let started = Instant::now();
    let mut columns = 0;
    for chunk in &chunks {
        let tile = survey(chunk);
        columns += tile.ground.iter().filter(|&&g| g != 0).count();
    }
    let per_chunk = started.elapsed() / chunks.len() as u32;
    println!(
        "[map] survey: {:?} per chunk over {} chunks ({} columns seen, world {} tall)",
        per_chunk,
        chunks.len(),
        columns,
        CHUNK_SIZE_Y
    );
    assert!(columns > 0, "real terrain surveyed as nothing");
    assert!(per_chunk < Duration::from_millis(20), "a survey took {per_chunk:?}");
}

/// **A grid asked at once is every column asked alone** -- on a planet,
/// across the date line, at a stride, over walked and unwalked cells.
/// The drawing reads the map through `sample` and the scenarios read it
/// through `at`; two answers would be a map that draws what the rules say
/// it does not know.
#[test]
fn a_grid_sample_is_every_column_asked_alone() {
    let mut map = ExploredMap::new();
    map.set_wrap(primitive_shared::wrap::Wrap::round(512, -256));
    for cx in -16..16 {
        for cz in -2..2 {
            let mut tile = Tile::uniform(Ground::Grass, 64);
            tile.set((cx & 15) as usize, 3, Ground::Water, 60);
            map.insert(ChunkPos::new(cx, cz), tile);
        }
    }
    // Walked: a band of cells round the date line, not all of the map.
    let cells: Vec<(i32, i32)> = (-40..40).flat_map(|x| (-3..2).map(move |z| (x, z))).collect();
    map.trail_arrived(cells, Vec::new(), true);
    for stride in [1, 2, 4] {
        let (x0, z0, w, h) = (230, -30, 40, 20);
        let grid = map.sample(x0, z0, stride, w, h);
        for j in 0..h {
            for i in 0..w {
                let (x, z) = (x0 + i as i32 * stride, z0 + j as i32 * stride);
                assert_eq!(grid[j * w + i], map.at(x, z), "stride {stride}: the grid and the column differ at {x},{z}");
            }
        }
    }
    // ...and the question about a square agrees with its columns.
    assert!(map.walked_any(230, -30, 300, 0));
    assert!(!map.walked_any(230, 40, 300, 90), "a square nobody walked was walked");
}

/// **On a globe a square of the map is asked in each row's own ring.** A
/// cell walked just inside the west end of its row's range, half a ring
/// from home, is asked by a player standing a ring east of it, in a band
/// whose north row is another ring: wrapped by the north row, as it was,
/// the cell was looked for seventy-odd blocks off and the tile was left
/// blank over ground the player had walked.
#[test]
fn a_map_square_across_the_globes_range_edge_finds_the_cells_walked_in_every_row() {
    use primitive_shared::wrap::{Row, Wrap};
    let wrap = Wrap::rings_about_home(65536, 0, 0);
    let mut map = ExploredMap::new();
    map.set_wrap(wrap);
    // Forty-five degrees north: neighbouring rows differ by tens of blocks.
    let (north, south) = (Row(-512), Row(-511));
    assert_ne!(wrap.ring(north), wrap.ring(south), "the test wants two rings");
    let cell = primitive_shared::trail::CELL;
    let z = south.0 * 16 + 4;
    let walked_x = wrap.west(south) + cell;
    map.trail_arrived(vec![(walked_x.div_euclid(cell), z.div_euclid(cell))], Vec::new(), true);
    // The player's frame: the same cell a ring east, past the range's end.
    let x = walked_x + wrap.ring(south).expect("a globe");
    assert_eq!(wrap.wrap_block(x, south), walked_x);
    let band = (x - 32, north.0 * 16, x + 32, (south.0 + 1) * 16);
    assert!(map.walked_any(band.0, band.1, band.2, band.3), "a walked cell in the band's second row was not found");
    // The north row alone holds nothing walked, at that x or its ring's.
    assert!(!map.walked_any(band.0, band.1, band.2, south.0 * 16), "the north row was walked where nobody went");
}

/// **A walk across a globe's range edge is one line**: the pen lifts over
/// a jump, and a step from one row's end of its ring to the next row's
/// start is not one, though the two rows' ranges begin at different x.
#[test]
fn a_walk_across_the_globes_range_edge_is_one_unbroken_line() {
    use primitive_shared::wrap::{Row, Wrap};
    let wrap = Wrap::rings_about_home(65536, 0, 0);
    let mut map = ExploredMap::new();
    map.set_wrap(wrap);
    let edge = wrap.west(Row(-512));
    for cx in edge / 16 - 8..edge / 16 + 8 {
        for cz in -515..-509 {
            map.insert(ChunkPos::new(cx, cz), Tile::uniform(Ground::Water, 60));
        }
    }
    map.pretend_walked(Vec::new());
    for i in 0..80 {
        let t = i as f32 * 0.08;
        map.walked_to(edge - 60 + (t * 20.0) as i32, -8192 + (20.0 * (t * 1.3).sin()) as i32);
    }
    let walked = map.walk().to_vec();
    assert!(walked.len() > 20, "the walk was not kept: {walked:?}");
    assert!(!walked.contains(&WALK_BREAK), "the pen lifted on a walk with no jump in it: {walked:?}");
}

/// The walk is a point every few blocks inside the trail, the pen lifts
/// over a jump, and it comes back from its file as it went in.
#[test]
fn the_walk_is_kept_beside_the_map_and_read_back() {
    let dir = std::env::temp_dir().join(format!("primitive-walk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("explored.map");
    let mut map = ExploredMap::open(path.clone());
    map.trail_arrived((-20..20).flat_map(|x| (-20..20).map(move |z| (x, z))).collect(), Vec::new(), true);
    for x in 0..40 {
        map.walked_to(x, 5);
    }
    map.walked_to(100, 5);
    // Off the trail: not drawn, not kept.
    map.walked_to(5_000, 5);
    let walked = map.walk().to_vec();
    assert_eq!(walked.iter().filter(|&&p| p == WALK_BREAK).count(), 1, "a jump of sixty blocks did not lift the pen: {walked:?}");
    assert_eq!(walked.iter().filter(|&&p| p != WALK_BREAK).count(), 11, "{walked:?}");
    map.save().expect("saved");
    assert_eq!(ExploredMap::open(path).walk(), &walked[..]);
    let _ = std::fs::remove_dir_all(&dir);
}
