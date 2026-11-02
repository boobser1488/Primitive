use super::*;
use primitive_shared::types::Chunk;

/// **The bodies the frame draws are the bodies in the world**: found in
/// a chunk as it arrives, added by the edit that lays one, dropped by the
/// edit that rots it to bones -- with its clothes -- and by the chunk
/// going out of range. Clothes heard before the chunk arrived are kept.
#[test]
fn the_bodies_drawn_are_the_bodies_lying_in_the_loaded_world() {
    use primitive_shared::types::{BLOCK_CORPSE, BLOCK_IRON_HELM, BLOCK_REMAINS, CHUNK_VOLUME};
    let mut chunks = ChunkManager::new(4);
    let mut helm = [BLOCK_AIR; primitive_shared::equipment::POSITIONS];
    helm[0] = BLOCK_IRON_HELM;
    chunks.note_body_worn((19, 40, 3), helm);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    blocks[Chunk::index(3, 40, 3)] = BLOCK_CORPSE;
    chunks.insert(Chunk { pos: ChunkPos::new(1, 0), blocks });
    let bodies: Vec<Body> = chunks.bodies().collect();
    assert_eq!(bodies, vec![Body { cell: (19, 40, 3), worn: helm }]);
    assert!(chunks.body_in_column(19, 3, 38, 43) && !chunks.body_in_column(19, 4, 0, 255));

    chunks.apply_block_update(20, 41, 5, BLOCK_CORPSE);
    assert_eq!(chunks.bodies().count(), 2);
    chunks.apply_block_update(19, 40, 3, BLOCK_REMAINS);
    assert_eq!(chunks.bodies().map(|b| b.cell).collect::<Vec<_>>(), vec![(20, 41, 5)]);
    chunks.apply_block_update(19, 40, 3, BLOCK_CORPSE);
    assert_eq!(chunks.bodies().find(|b| b.cell == (19, 40, 3)).map(|b| b.worn), Some([BLOCK_AIR; primitive_shared::equipment::POSITIONS]), "the bones kept the helmet");
    chunks.unload(ChunkPos::new(1, 0));
    assert_eq!(chunks.bodies().count(), 0);
}

/// **A lid goes up while somebody is at the chest and comes down after**,
/// and the chunk is meshed again exactly twice: once when the frame takes
/// the lid and once when it gives it back.
///
/// The rest of the swing is the frame's, and nothing about it touches the
/// chunk -- which is the whole reason the lid is not a block id.
#[test]
fn a_chest_lid_swings_up_while_it_is_open_and_is_handed_back_to_the_mesh_shut() {
    use primitive_shared::types::{BLOCK_CHEST, CHUNK_VOLUME};
    const AT: (i32, i32, i32) = (3, 40, 3);
    let here = ChunkPos::new(0, 0);
    let mut chunks = ChunkManager::new(4);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    blocks[Chunk::index(3, 40, 3)] = BLOCK_CHEST;
    chunks.insert(Chunk { pos: here, blocks });

    assert!(chunks.note_chest_lid(AT, true), "the chunk was not meshed again for a lid leaving it");
    assert_eq!(chunks.lids_in(here), vec![AT], "the mesher was not told to leave the lid out");
    // Told twice -- a second player at the same chest -- changes nothing.
    assert!(!chunks.note_chest_lid(AT, true), "the chunk was meshed again for a lid it had already given up");
    chunks.note_meshed_lids(here, &[AT]);

    // Halfway through the swing and at the top of it.
    assert!(chunks.advance_lids(LID_SWING_SECONDS / 2.0).is_empty());
    let halfway = chunks.open_lids().next().expect("the lid stopped being drawn while it was open").2;
    assert!(halfway > 0.0 && halfway < LID_OPEN, "a lid halfway up is at {halfway}");
    assert!(chunks.advance_lids(LID_SWING_SECONDS).is_empty(), "an open lid was handed back to the mesh");
    assert_eq!(chunks.open_lids().next().map(|lid| lid.2), Some(LID_OPEN), "the lid opened further than it opens");

    chunks.note_chest_lid(AT, false);
    assert!(chunks.advance_lids(LID_SWING_SECONDS / 2.0).is_empty(), "a lid still falling was handed back");
    assert!(chunks.open_lids().next().is_some());
    assert_eq!(chunks.advance_lids(LID_SWING_SECONDS), vec![AT], "a lid that came to rest was not handed back");
    assert!(chunks.lids_in(here).is_empty(), "the next mesh still leaves the shut lid out");
    chunks.note_meshed_lids(here, &[]);
    assert_eq!(chunks.open_lids().count(), 0, "a shut lid is still being drawn by the frame");
}

/// **"сундук мерцает при анимации": on every frame of an opening and a
/// shutting, exactly one of the chunk mesh and the frame draws the lid.**
///
/// The mesh the picture is made of is the one *on screen*, which lands
/// frames after it is asked for. This plays the handover with meshes
/// landing up to seven frames late, the way `collect_worker_results`
/// lands them, and counts the lids drawn on every frame. Before the
/// handover waited for the mesh it counted two on the way up and none
/// on the way down.
#[test]
fn a_chest_lid_is_drawn_once_on_every_frame_of_its_swing_however_late_the_mesh_lands() {
    use primitive_shared::types::{BLOCK_CHEST, CHUNK_VOLUME};
    const AT: (i32, i32, i32) = (3, 40, 3);
    let here = ChunkPos::new(0, 0);
    for delay in [0usize, 1, 3, 7] {
        let mut chunks = ChunkManager::new(4);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        blocks[Chunk::index(3, 40, 3)] = BLOCK_CHEST;
        chunks.insert(Chunk { pos: here, blocks });
        // What the mesh on screen leaves out, and the meshes asked for
        // and not landed yet, each with how many frames it has to go.
        let mut on_screen: Vec<(i32, i32, i32)> = Vec::new();
        // Each with the frames it has to go and the lids it leaves out.
        type InFlight = Vec<(usize, Vec<(i32, i32, i32)>)>;
        let mut in_flight: InFlight = Vec::new();
        let frame = 1.0 / 60.0;
        for step in 0..120 {
            if step == 5 && chunks.note_chest_lid(AT, true) {
                in_flight.push((delay, chunks.lids_in(here)));
            }
            if step == 60 && chunks.note_chest_lid(AT, false) {
                in_flight.push((delay, chunks.lids_in(here)));
            }
            // Land what is due, then step the swing: the frame loop's own
            // order.
            for (due, left_out) in in_flight.iter() {
                if *due == 0 {
                    on_screen = left_out.clone();
                    chunks.note_meshed_lids(here, left_out);
                }
            }
            in_flight.retain(|(due, _)| *due > 0);
            for (due, _) in in_flight.iter_mut() {
                *due -= 1;
            }
            if !chunks.advance_lids(frame).is_empty() {
                in_flight.push((delay, chunks.lids_in(here)));
            }
            let by_mesh = usize::from(!on_screen.contains(&AT));
            let by_frame = chunks.open_lids().count();
            assert_eq!(
                by_mesh + by_frame,
                1,
                "a mesh {delay} frames late, frame {step}: the chunk drew {by_mesh} lids and the frame {by_frame}"
            );
        }
        assert_eq!(chunks.open_lids().count(), 0, "the lid was never given back ({delay} frames late)");
        assert!(on_screen.is_empty());
    }
}

/// **A loaded chunk of sky keeps no block memory, and one edit in it
/// costs one section's worth.** The property the manager's storage
/// was changed for: a flat chunk was 131 KB whatever was in it, so a
/// streamed horizon of open air cost the same as a mountain.
#[test]
fn a_loaded_chunk_of_sky_keeps_no_block_memory_until_something_is_put_in_it() {
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk {
        pos: ChunkPos::new(0, 0),
        blocks: vec![BLOCK_AIR; primitive_shared::types::CHUNK_VOLUME],
    });
    assert_eq!(chunks.heap_bytes(), 0);

    chunks.apply_block_update(3, 100, 3, primitive_shared::types::BLOCK_STONE);
    let one_section = primitive_shared::packed::SECTION_CELLS / 2;
    assert!(
        chunks.heap_bytes() >= one_section && chunks.heap_bytes() < one_section + 64,
        "one block of stone in the sky cost {} bytes",
        chunks.heap_bytes()
    );
    assert_eq!(chunks.block_at(3, 100, 3), Some(primitive_shared::types::BLOCK_STONE));
    assert_eq!(chunks.block_at(3, 101, 3), Some(BLOCK_AIR));
}

/// **The regression test for a twelve-second load.**
///
/// Requests used to come out of a `HashSet` in hash order, so the
/// ground under the player was somewhere in the middle of eighteen
/// hundred of them -- and the client will not let anybody move
/// until the three-by-three around them has arrived. Measured at
/// 12.8 seconds to spawn on a world that streams a hundred and
/// sixty chunks a second; the fix took it to under a fifth of one.
///
/// What is checked is the property rather than the whole order: the
/// nine chunks the spawn gate waits on have to be the first nine
/// asked for.
#[test]
fn the_ground_underfoot_is_asked_for_first() {
    let mut chunks = ChunkManager::new(12);
    let centre = ChunkPos::new(40, -17);
    let (to_request, _) = chunks.update(centre, Instant::now());
    assert!(
        to_request.len() > 300,
        "the fixture asked for {} chunks, which is not a stream",
        to_request.len()
    );

    let first_nine: HashSet<ChunkPos> = to_request.iter().take(9).copied().collect();
    for dx in -1..=1 {
        for dz in -1..=1 {
            let under = ChunkPos::new(centre.x + dx, centre.z + dz);
            assert!(
                first_nine.contains(&under),
                "{under:?} -- part of the spawn gate -- was not in the first nine                      of {} requests",
                to_request.len()
            );
        }
    }

    // ...and it is sorted the whole way out, not merely at the
    // front: the horizon should fill in from the middle.
    let distance = |pos: &ChunkPos| {
        let (dx, dz) = ((pos.x - centre.x) as i64, (pos.z - centre.z) as i64);
        dx * dx + dz * dz
    };
    assert!(
        to_request.windows(2).all(|w| distance(&w[0]) <= distance(&w[1])),
        "the request list is not in distance order"
    );
}
use primitive_shared::types::{BLOCK_STONE, CHUNK_VOLUME};

fn chunk(pos: ChunkPos) -> Chunk {
    Chunk {
        pos,
        blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
    }
}

/// How many chunks the streamed disc holds at a radius.
///
/// Written out here rather than taken from `inside`, so a test of
/// the shape is a test rather than a restatement: this is the
/// arithmetic a person would do on paper.
fn disc(radius: i32) -> usize {
    let mut n = 0;
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            let near = dx.abs() <= 1 && dz.abs() <= 1;
            if near || dx * dx + dz * dz <= radius * radius {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn the_streamed_area_is_a_disc_and_not_a_square() {
    // **What the corners cost.** A square reaches `r` chunks along
    // the axes and half again into the corners, and those corners
    // are the ones the fog was already hiding: at the stock distance
    // of six it is fifty-six chunks generated, sent, lit, meshed and
    // drawn to be invisible.
    let mut chunks = ChunkManager::new(6);
    let centre = ChunkPos::new(0, 0);
    let (requested, _) = chunks.update(centre, Instant::now());
    let asked: std::collections::HashSet<ChunkPos> = requested.into_iter().collect();

    assert!(
        asked.contains(&ChunkPos::new(6, 0)) && asked.contains(&ChunkPos::new(0, -6)),
        "the disc must reach its full radius along the axes"
    );
    assert!(
        !asked.contains(&ChunkPos::new(6, 6)) && !asked.contains(&ChunkPos::new(-5, -5)),
        "a corner of the old square was still asked for"
    );
    assert_eq!(asked.len(), disc(6));
    assert!(asked.len() * 4 < 13 * 13 * 3, "the disc saved less than a quarter");
}

#[test]
fn the_nine_chunks_underfoot_are_never_a_matter_of_distance() {
    // At a radius of one a strict disc is a plus, and the four
    // corners it leaves out are four of the nine `is_area_ready`
    // waits for -- so the loading gate would wait for terrain the
    // streamer had decided never to ask for.
    let mut chunks = ChunkManager::new(1);
    let centre = ChunkPos::new(0, 0);
    let (requested, _) = chunks.update(centre, Instant::now());
    for pos in requested {
        chunks.insert(chunk(pos));
    }
    assert_eq!(chunks.loaded_count(), 9, "the 3x3 under the player");
    assert!(chunks.is_area_ready(centre), "the loading gate would never open");
}

#[test]
fn the_fog_is_told_where_the_world_stops() {
    // The number the fade is clamped to, and it is not the one the
    // back of an envelope gives. At a radius of eight the nearest
    // unstreamed cell is (7, 4) -- six chunks and three of clearance
    // away, 107 blocks -- rather than anything on the diagonal, and
    // a fog that ran the full 128 would have open sky under its last
    // sixth.
    let chunks = ChunkManager::new(8);
    let reach = chunks.loaded_radius_blocks();
    assert!(
        (reach - 16.0 * (45f32).sqrt()).abs() < 0.01,
        "the reach at radius 8 should be the (7,4) gap: {reach}"
    );
    assert!(reach < 8.0 * 16.0, "a disc cannot reach as far as its own axis");

    // ...and it follows the setting rather than being worked out
    // once.
    let mut grown = ChunkManager::new(8);
    grown.set_render_distance(16);
    assert!(grown.loaded_radius_blocks() > reach * 1.5);
}

#[test]
fn the_render_distance_can_change_without_losing_the_world() {
    // Rebuilding the manager would drop every chunk and mesh and
    // stream the world back from nothing -- a second of empty sky
    // for a setting the player expects to apply quietly.
    let mut chunks = ChunkManager::new(2);
    let centre = ChunkPos::new(0, 0);
    let now = Instant::now();
    let (requested, _) = chunks.update(centre, now);
    for pos in &requested {
        chunks.insert(Chunk {
            pos: *pos,
            blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
        });
    }
    let before = chunks.loaded_count();
    // The disc at radius 2, plus the four diagonals every radius
    // keeps -- see `inside`. The square would have been 25.
    assert_eq!(before, disc(2), "the disc at distance 2");

    chunks.set_render_distance(3);
    assert_eq!(chunks.render_distance(), 3);
    assert_eq!(chunks.loaded_count(), before, "it threw the world away");

    // And the next scan asks for the new ring even though the
    // player has not moved.
    let (more, unload) = chunks.update(centre, now);
    assert_eq!(more.len(), disc(3) - disc(2), "the new ring was not requested");
    assert!(unload.is_empty());
}

#[test]
fn shrinking_the_render_distance_unloads_the_outer_ring() {
    let mut chunks = ChunkManager::new(3);
    let centre = ChunkPos::new(0, 0);
    let now = Instant::now();
    let (requested, _) = chunks.update(centre, now);
    for pos in &requested {
        chunks.insert(Chunk {
            pos: *pos,
            blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
        });
    }

    chunks.set_render_distance(1);
    let (request, unload) = chunks.update(centre, now);
    assert!(request.is_empty());
    assert_eq!(unload.len(), disc(3) - disc(1), "the outer rings should go");
}

#[test]
fn setting_the_same_render_distance_changes_nothing() {
    let mut chunks = ChunkManager::new(4);
    let now = Instant::now();
    chunks.update(ChunkPos::new(0, 0), now);
    chunks.set_render_distance(4);
    // The scan state is untouched, so a no-op setting does not cost
    // a full rescan every time the player nudges another slider.
    let (request, unload) = chunks.update(ChunkPos::new(0, 0), now);
    assert!(request.is_empty() && unload.is_empty());
}

#[test]
fn a_render_distance_of_zero_is_refused() {
    let mut chunks = ChunkManager::new(4);
    chunks.set_render_distance(0);
    assert!(chunks.render_distance() >= 1, "a world with no chunks is not a world");
}

#[test]
fn a_dropped_request_is_retried() {
    let mut cm = ChunkManager::new(1);
    // Retry window deliberately longer than the 500 ms rescan
    // interval, so the two timers can be told apart below.
    cm.retry_after = Duration::from_millis(1000);
    let now = Instant::now();
    let (first, _) = cm.update(ChunkPos::new(0, 0), now);
    assert_eq!(first.len(), 9, "3x3 ring around the player");

    // Nothing arrived; before the retry window nothing is re-sent.
    let (again, _) = cm.update(ChunkPos::new(0, 0), now + Duration::from_millis(600));
    assert!(again.is_empty(), "retried far too eagerly");

    // After the window, everything still missing is asked for again.
    let (retried, _) = cm.update(ChunkPos::new(0, 0), now + Duration::from_millis(1200));
    assert_eq!(retried.len(), 9);
    assert_eq!(cm.retries_sent, 9);
}

#[test]
fn an_arrived_chunk_is_not_requested_again() {
    let mut cm = ChunkManager::new(1);
    cm.retry_after = Duration::from_millis(10);
    let now = Instant::now();
    cm.update(ChunkPos::new(0, 0), now);
    cm.insert(chunk(ChunkPos::new(0, 0)));
    let (retried, _) = cm.update(ChunkPos::new(0, 0), now + Duration::from_secs(2));
    assert!(!retried.contains(&ChunkPos::new(0, 0)));
    assert_eq!(cm.pending_count(), 8);
}

#[test]
fn walking_away_unloads_and_stops_chasing() {
    let mut cm = ChunkManager::new(1);
    let now = Instant::now();
    cm.update(ChunkPos::new(0, 0), now);
    cm.insert(chunk(ChunkPos::new(0, 0)));

    let (_, unload) = cm.update(ChunkPos::new(50, 50), now + Duration::from_secs(1));
    assert_eq!(unload, vec![ChunkPos::new(0, 0)]);
    // The old pending set must not linger, or we'd keep re-requesting
    // chunks on the other side of the map forever.
    assert!(cm.pending_count() <= 9);
}

#[test]
fn neighbour_lookup_finds_the_right_chunk() {
    let mut cm = ChunkManager::new(2);
    cm.insert(chunk(ChunkPos::new(0, 0)));
    cm.insert(chunk(ChunkPos::new(1, 0)));
    assert!(cm.neighbour(ChunkPos::new(0, 0), 1, 0).is_some());
    assert!(cm.neighbour(ChunkPos::new(0, 0), 0, 1).is_none());
}

#[test]
fn a_no_op_block_update_does_not_request_a_remesh() {
    let mut cm = ChunkManager::new(1);
    let mut c = chunk(ChunkPos::new(0, 0));
    c.set(1, 2, 3, BLOCK_STONE);
    cm.insert(c);
    assert_eq!(cm.apply_block_update(1, 2, 3, BLOCK_STONE), None);
    assert_eq!(
        cm.apply_block_update(1, 2, 3, BLOCK_AIR),
        Some(ChunkPos::new(0, 0))
    );
}
