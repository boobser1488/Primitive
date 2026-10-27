use super::*;
use primitive_shared::types::{BLOCK_AIR, BLOCK_GLOWSTONE};

/// **An edit made while its chunk was being generated is not lost.** The
/// generator read the overlay before the edit, the edit found no cached
/// chunk to update, and the chunk went in as drawn -- which is what put
/// grass back where a scenario had placed water. `insert` reads the
/// overlay again.
#[test]
fn an_edit_made_while_its_chunk_was_generating_is_in_the_chunk_that_goes_in() {
    let world = World::new(99, 64);
    let pos = ChunkPos::new(2, 3);
    let (x, y, z) = (2 * 16 + 5, 40, 3 * 16 + 7);
    let stale = world.generate(pos);
    assert!(world.set_block(x, y, z, BLOCK_GLOWSTONE));
    world.insert(stale);
    assert_eq!(world.cached_block(x, y, z), Some(BLOCK_GLOWSTONE), "the edit was lost to the chunk generated under it");
}

#[test]
fn edits_survive_eviction_and_regeneration() {
    // The whole point of the overlay: drop the chunk from RAM, ask for
    // it again, and the player's edit is still there.
    let world = World::new(99, 64);
    let pos = ChunkPos::new(2, 3);
    let generated = world.generate(pos);
    world.insert(generated);

    world.set_block(2 * 16 + 5, 30, 3 * 16 + 7, BLOCK_GLOWSTONE);
    assert_eq!(
        world.cached_block(2 * 16 + 5, 30, 3 * 16 + 7),
        Some(BLOCK_GLOWSTONE)
    );

    // Simulate eviction by regenerating from scratch.
    let regenerated = world.generate(pos);
    assert_eq!(regenerated.get(5, 30, 7), BLOCK_GLOWSTONE);
}

/// **The cache keeps a chunk packed, and it is still the chunk the
/// generator made, cell for cell.** The server hands chunks from here
/// to every player and reads them for water, items and the anticheat,
/// so a packing that lost a cell would be a world the server and its
/// clients disagree about. And the saving has to be real: a flat
/// chunk was 131 KB in this cache whatever was in it.
#[test]
fn the_cache_keeps_a_chunk_packed_and_answers_for_every_cell_as_generated() {
    let world = World::new(4242, 64);
    let pos = ChunkPos::new(0, 0);
    let generated = world.generate(pos);
    let flat = generated.blocks.clone();
    let cached = world.insert(generated);
    assert_eq!(cached.to_blocks(), flat, "the cache changed the chunk");
    let flat_bytes = flat.len() * std::mem::size_of::<BlockId>();
    assert!(
        cached.heap_bytes() * 4 < flat_bytes,
        "a cached chunk keeps {} bytes against {flat_bytes} flat",
        cached.heap_bytes()
    );

    // ...and an edit reaches the packed copy the way it reached the
    // flat one, high up where the sections are sky.
    assert!(world.set_block(5, 200, 7, BLOCK_GLOWSTONE));
    assert_eq!(world.cached_block(5, 200, 7), Some(BLOCK_GLOWSTONE));
    assert_eq!(world.cached_block(5, 201, 7), Some(BLOCK_AIR));
}

#[test]
fn out_of_range_edits_are_rejected() {
    let world = World::new(1, 64);
    assert!(!world.set_block(0, -1, 0, BLOCK_AIR));
    assert!(!world.set_block(0, CHUNK_SIZE_Y as i32, 0, BLOCK_AIR));
    assert!(world.set_block(0, 10, 0, BLOCK_AIR));
}

#[test]
fn cache_stays_bounded() {
    let world = World::new(5, 64);
    for x in 0..400 {
        let pos = ChunkPos::new(x, 0);
        let chunk = world.generate(pos);
        world.insert(chunk);
    }
    let stats = world.stats();
    // Per-shard cap is max(8, 64/32) = 8, so at most 32*8 = 256.
    assert!(
        stats.cached_chunks <= 256,
        "cache grew to {} chunks",
        stats.cached_chunks
    );
    assert!(stats.evicted_total > 0, "nothing was ever evicted");
}

#[test]
fn save_and_load_roundtrip() {
    let dir = std::env::temp_dir().join(format!("primitive_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let a = World::new(7, 128);
    a.set_block(10, 25, -30, BLOCK_GLOWSTONE);
    a.set_block(11, 25, -30, BLOCK_AIR);
    let saved = a.save(&dir).unwrap();
    assert_eq!(saved, 2);
    assert!(!a.has_unsaved_changes());

    let b = World::new(7, 128);
    let loaded = b.load(&dir).unwrap();
    assert_eq!(loaded, 2);
    let chunk = b.generate(ChunkPos::from_global(10, -30).0);
    b.insert(chunk);
    assert_eq!(b.cached_block(10, 25, -30), Some(BLOCK_GLOWSTONE));
    assert_eq!(b.cached_block(11, 25, -30), Some(BLOCK_AIR));

    let _ = std::fs::remove_dir_all(&dir);
}

/// **The water a hollow log holds is the world's, saved and rebuilt**
/// (`primitive_shared::held`): kept in its own file beside the edits, put
/// back over a chunk regenerated after eviction, taken away with the log,
/// and journalled for the clients.
#[test]
fn the_water_a_hollow_log_holds_is_saved_reloaded_and_goes_with_the_log() {
    let dir = std::env::temp_dir().join(format!("primitive_test_held_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let log = primitive_shared::hollow::hollow_log(primitive_shared::types::BLOCK_LOG, primitive_shared::types::Axis::X).unwrap();
    let (x, y, z) = (10, 25, -30);

    let a = World::new(7, 128);
    a.insert(a.generate(ChunkPos::from_global(x, z).0));
    a.set_block(x, y, z, log);
    assert!(a.set_held_water(x, y, z, 5));
    assert_eq!(a.held_water(x, y, z), Some(5));
    assert_eq!(a.take_held_changes(), vec![((x, y, z), 5)], "the level was not journalled for the clients");
    assert!(!a.set_held_water(x + 1, y, z, 5), "a cell with no holder in it took water");
    a.save(&dir).unwrap();
    assert!(dir.join(HELD_FILE).exists(), "the held water was not saved");

    let b = World::new(7, 128);
    b.load(&dir).unwrap();
    b.insert(b.generate(ChunkPos::from_global(x, z).0));
    assert_eq!(b.cached_block(x, y, z), Some(log));
    assert_eq!(b.held_water(x, y, z), Some(5), "the log's water was not there after a load");
    assert_eq!(b.held_in(ChunkPos::from_global(x, z).0).len(), 1);
    // The log taken away takes its level with it: the layer never keeps
    // water for a cell with no holder in it.
    b.set_block(x, y, z, BLOCK_AIR);
    assert_eq!(b.held_water(x, y, z), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A save written before held water reads as one with none.
#[test]
fn a_save_without_held_water_loads_as_one_holding_none() {
    let dir = std::env::temp_dir().join(format!("primitive_test_no_held_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let a = World::new(7, 128);
    a.set_block(10, 25, -30, BLOCK_GLOWSTONE);
    a.save(&dir).unwrap();
    std::fs::remove_file(dir.join(HELD_FILE)).unwrap();
    let b = World::new(7, 128);
    assert_eq!(b.load(&dir).unwrap(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_old_lone_rack_loads_as_a_hide_frame_and_a_whole_rack_stays_the_larder() {
    use primitive_shared::types::{
        block_facing, block_kind, faced, rack_cells, rack_is_loaded, rack_with_hide, Facing, BLOCK_DRYING_RACK,
        BLOCK_HIDE_FRAME,
    };
    let dir = std::env::temp_dir().join(format!("primitive_test_frames_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let a = World::new(7, 128);
    // A lone rack with a skin in it, as a save from before the rack of
    // two by two has one -- and one without.
    let skinned = rack_with_hide(faced(BLOCK_DRYING_RACK, Facing::East), true);
    a.set_block(40, 200, 40, skinned);
    a.set_block(44, 200, 40, faced(BLOCK_DRYING_RACK, Facing::West));
    // ...and a whole rack, four cells.
    for ((x, y, z), cell) in rack_cells((50, 200, 50), Facing::North) {
        a.set_block(x, y, z, cell);
    }
    a.save(&dir).unwrap();

    let b = World::new(7, 128);
    b.load(&dir).unwrap();
    for at in [(40, 200, 40), (50, 200, 50)] {
        b.insert(b.generate(ChunkPos::from_global(at.0, at.2).0));
    }
    let frame = b.cached_block(40, 200, 40).unwrap();
    assert_eq!(block_kind(frame), BLOCK_HIDE_FRAME, "a lone rack loaded as {frame}");
    assert!(rack_is_loaded(frame), "the skin in the frame was lost on the way");
    assert_eq!(block_facing(frame), Facing::East, "the frame turned round");
    assert_eq!(block_kind(b.cached_block(44, 200, 40).unwrap()), BLOCK_HIDE_FRAME);
    for ((x, y, z), cell) in rack_cells((50, 200, 50), Facing::North) {
        assert_eq!(b.cached_block(x, y, z), Some(cell), "a cell of a whole rack changed");
    }
    // ...and it is written back, so the next start has nothing to do.
    assert!(b.has_unsaved_changes(), "the frames would be framed again every start");
    let _ = std::fs::remove_dir_all(&dir);
}

/// **A two-cell lean-to from an older build is taken down on load, and a
/// whole hut is left standing.** The old tent's two cells are the hut's
/// mouth and middle to the rules now, and the middle would draw fifteen
/// cells of thatch over the two that collide.
#[test]
fn an_old_two_cell_lean_to_is_taken_down_on_load_and_a_whole_one_stands() {
    use primitive_shared::types::{bed_half_of, Facing, BLOCK_AIR, BLOCK_LEAN_TO};
    let dir = std::env::temp_dir().join(format!("primitive_test_lean_to_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let a = World::new(7, 128);
    a.set_block(40, 200, 40, bed_half_of(BLOCK_LEAN_TO, Facing::South, false));
    a.set_block(40, 200, 39, bed_half_of(BLOCK_LEAN_TO, Facing::South, true));
    let hut = primitive_shared::lean_to::cells((60, 200, 60), Facing::East);
    for ((x, y, z), cell) in hut {
        a.set_block(x, y, z, cell);
    }
    a.save(&dir).unwrap();

    let b = World::new(7, 128);
    b.load(&dir).unwrap();
    for at in [(40, 200, 40), (60, 200, 60)] {
        b.insert(b.generate(ChunkPos::from_global(at.0, at.2).0));
    }
    assert_eq!(b.cached_block(40, 200, 40), Some(BLOCK_AIR), "the old tent's foot stayed");
    assert_eq!(b.cached_block(40, 200, 39), Some(BLOCK_AIR), "the old tent's head stayed");
    for ((x, y, z), cell) in hut {
        assert_eq!(b.cached_block(x, y, z), Some(cell), "a cell of a whole hut changed");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The cells the player's collider occupies at a spawn point.
fn spawn_cells(world: &World) -> (i32, i32, i32, i32) {
    let (x, y, z) = world.spawn_point();
    (x.floor() as i32, y.floor() as i32, z.floor() as i32, y as i32)
}

#[test]
fn a_player_never_spawns_inside_a_block() {
    // The bug: the spawn height came from the *generator*, which
    // knows the shape of the ground and nothing about what is
    // standing on it or has been built on it. Every one of these
    // used to put the player inside something.
    use primitive_shared::types::{is_collidable, BLOCK_STONE};

    for seed in [1u32, 7, 99, 1337, 40_000] {
        let world = World::new(seed, 256);
        let (gx, _, gz, _) = spawn_cells(&world);

        // A tower where the player is about to appear -- which is
        // what a shelter built at spawn looks like to this code, and
        // what a tree that grew there looks like too.
        let ground = world.spawn_point().1 as i32;
        for gy in ground..(ground + 6) {
            assert!(world.set_block(gx, gy, gz, BLOCK_STONE));
        }

        let (x, y, z) = world.spawn_point();
        let (cx, cz) = (x.floor() as i32, z.floor() as i32);
        for offset in 0..PLAYER_CELLS {
            let block = world.cached_block(cx, y as i32 + offset, cz).unwrap();
            assert!(
                !is_collidable(block),
                "seed {seed}: spawned inside {block:#x} at y = {}",
                y as i32 + offset
            );
        }
        assert!(
            y as i32 >= ground + 6,
            "seed {seed}: spawned at {y}, below the top of the tower at {}",
            ground + 6
        );
    }
}

#[test]
fn a_spawn_point_has_a_floor_under_it() {
    // Not merely "somewhere they fit": a spawn point in mid-air is a
    // fall, and a fall at spawn is fall damage before the player has
    // pressed anything.
    use primitive_shared::types::is_collidable;

    for seed in [3u32, 21, 500, 8_192] {
        let world = World::new(seed, 256);
        let (x, y, z) = world.spawn_point();
        let under = world
            .cached_block(x.floor() as i32, y as i32 - 1, z.floor() as i32)
            .unwrap();
        assert!(
            is_collidable(under),
            "seed {seed}: nothing to stand on under the spawn point"
        );
    }
}

#[test]
fn a_hole_at_the_spawn_column_is_still_a_spawn_point() {
    // The other half: somebody digs out the spawn and there is no
    // floor to be found above the ground. Refusing to answer is not
    // an option -- a respawn has to go somewhere -- so the player is
    // put where they fit and allowed to fall.
    use primitive_shared::types::{is_collidable, BLOCK_AIR};

    let world = World::new(4242, 256);
    let (x, y, z) = world.spawn_point();
    let (gx, gz) = (x.floor() as i32, z.floor() as i32);
    for gy in 0..(y as i32 + 8) {
        world.set_block(gx, gy, gz, BLOCK_AIR);
    }

    let (_, y, _) = world.spawn_point();
    assert!(y >= 0.0, "the spawn point left the world");
    for offset in 0..PLAYER_CELLS {
        let block = world.cached_block(gx, y as i32 + offset, gz).unwrap();
        assert!(!is_collidable(block), "spawned inside {block:#x}");
    }
}

#[test]
fn the_spawn_point_does_not_need_the_chunk_to_be_cached() {
    // The first player to join is the case: nothing has been sent to
    // anybody, so nothing is in the cache, and a lookup that reads
    // air for an uncached chunk would answer "the ground is at zero"
    // -- which is the same bug wearing a different hat.
    let world = World::new(2024, 256);
    assert_eq!(world.stats().cached_chunks, 0, "nothing should be cached yet");
    let (_, y, _) = world.spawn_point();
    assert!(
        y > 1.0,
        "spawned at {y}, which is what reading air for an unloaded chunk gives"
    );
}

#[test]
fn logging_back_in_where_the_world_has_moved_does_not_bury_you() {
    // **The bug the screenshot showed.** A saved position is a place
    // in a world that has since changed -- somebody built there, or
    // the generator itself grew a tree where the player was standing
    // -- and the profile store cannot tell, because it has never
    // seen a world. Coming back inside a block welds the player in
    // place: every direction out of it is blocked by it.
    use primitive_shared::types::{is_collidable, BLOCK_STONE};

    let world = World::new(555, 256);
    let (x, y, z) = world.spawn_point();
    let (gx, gz) = (x.floor() as i32, z.floor() as i32);

    // Somebody built a solid pillar over where the player logged
    // out, which is what a new tree looks like to this code.
    for gy in (y as i32)..(y as i32 + 5) {
        assert!(world.set_block(gx, gy, gz, BLOCK_STONE));
    }

    let (sx, sy, sz) = world.safe_position((f64::from(x), f64::from(y), f64::from(z)));
    assert_eq!((sx, sz), (f64::from(x), f64::from(z)), "it moved them off their own column");
    for offset in 0..PLAYER_CELLS {
        let block = world.cached_block(gx, sy as i32 + offset, gz).unwrap();
        assert!(
            !is_collidable(block),
            "came back inside {block:#x} at y = {}",
            sy as i32 + offset
        );
    }
    assert!(sy > f64::from(y), "it put them below the pillar rather than on it");
}

#[test]
fn a_position_that_is_still_clear_is_left_exactly_alone() {
    // The common case by an enormous margin, and it has to be
    // untouched: a player who logs out on a ledge and is nudged up
    // a block every time would climb the world one session at a
    // time.
    let world = World::new(77, 256);
    let spawn = world.spawn_point();
    assert_eq!(world.safe_position(primitive_shared::geometry::wide(spawn)), primitive_shared::geometry::wide(spawn));

    // ...including well up in the air, which is a legal place to be
    // and not this function's business to correct.
    let flying = (spawn.0, spawn.1 + 20.0, spawn.2);
    assert_eq!(world.safe_position(primitive_shared::geometry::wide(flying)), primitive_shared::geometry::wide(flying));
}

#[test]
fn a_hopeless_column_falls_back_to_the_spawn_point() {
    use primitive_shared::types::BLOCK_STONE;

    let world = World::new(88, 256);
    let (x, _, z) = world.spawn_point();
    // Filled to the sky a long way from spawn: nothing in this
    // column is a position, so the answer has to come from
    // somewhere else.
    let (gx, gz) = (x.floor() as i32 + 300, z.floor() as i32 + 300);
    for gy in 0..CHUNK_SIZE_Y as i32 {
        world.set_block(gx, gy, gz, BLOCK_STONE);
    }
    let answer = world.safe_position((f64::from(gx as f32 + 0.5), 30.0, f64::from(gz as f32 + 0.5)));
    assert_eq!(answer, primitive_shared::geometry::wide(world.spawn_point()));
}

#[test]
fn nonsense_coordinates_are_refused_rather_than_believed() {
    let world = World::new(99, 256);
    for bad in [
        (f32::NAN, 40.0, 0.0),
        (0.0, f32::INFINITY, 0.0),
        (0.0, 40.0, f32::NAN),
    ] {
        assert_eq!(world.safe_position(primitive_shared::geometry::wide(bad)), primitive_shared::geometry::wide(world.spawn_point()));
    }
}

#[test]
fn missing_save_file_is_not_an_error() {
    let world = World::new(1, 64);
    let dir = std::env::temp_dir().join("primitive_definitely_missing_dir");
    assert_eq!(world.load(&dir).unwrap(), 0);
}

/// A cleared patch of the test world with a table standing in a field of
/// snow four eighths deep, and the table's cell.
fn table_in_the_snow() -> (World, (i32, i32, i32)) {
    use primitive_shared::types::{BLOCK_GRASS, BLOCK_TABLE};
    let world = World::with_preset(7, primitive_shared::worldgen::Preset::Test, 1024);
    for cx in -1..=1 {
        for cz in -1..=1 {
            let chunk = world.generate(ChunkPos::new(cx, cz));
            world.insert(chunk);
        }
    }
    let ground = primitive_shared::showcase::GROUND_Y;
    for x in -6..=6 {
        for z in -6..=6 {
            world.set_block(x, ground, z, BLOCK_GRASS);
            for y in ground + 2..ground + 8 {
                world.set_block(x, y, z, BLOCK_AIR);
            }
            world.set_block(x, ground + 1, z, primitive_shared::dig::snow_layer(4));
        }
    }
    let at = (0, ground + 1, 0);
    world.set_block(at.0, at.1, at.2, BLOCK_TABLE);
    (world, at)
}

/// **A thing that goes out of the snow by anything at all leaves the snow
/// it stood in** -- a torch burnt away, a crop eaten, a rack's other cells,
/// a sapling grown into a tree: they all write air through `set_block`, and
/// only the player's break used to leave the snow (`drift::left_behind`),
/// so each of the others left a pit the thing's shape in a white field.
#[test]
fn air_written_over_a_table_standing_in_snow_leaves_the_snow_it_stood_in() {
    let (world, (x, y, z)) = table_in_the_snow();
    assert!(world.set_block(x, y, z, BLOCK_AIR));
    assert_eq!(world.cached_block(x, y, z), Some(primitive_shared::dig::snow_layer(4)), "the table left a pit");
}

/// **...and digging the snow beside it digs it**: air written over snow is
/// the snow shovelled, melted or thawed, and stays air, the table in its
/// own cell untouched.
#[test]
fn digging_the_snow_next_to_a_table_leaves_no_snow_behind() {
    let (world, (x, y, z)) = table_in_the_snow();
    assert!(world.set_block(x + 1, y, z, BLOCK_AIR));
    assert_eq!(world.cached_block(x + 1, y, z), Some(BLOCK_AIR), "the dug snow came back");
    assert_eq!(world.cached_block(x, y, z), Some(primitive_shared::types::BLOCK_TABLE));
    // ...and a cover thawed off beside it, the same.
    world.set_block(x - 1, y, z, primitive_shared::types::BLOCK_SNOW_COVER);
    assert!(world.set_block(x - 1, y, z, BLOCK_AIR));
    assert_eq!(world.cached_block(x - 1, y, z), Some(BLOCK_AIR), "a thawed cover came back");
}
