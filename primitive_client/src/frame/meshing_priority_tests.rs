use super::*;
use primitive_shared::types::{Chunk, CHUNK_VOLUME};

fn world_with_one_chunk(pos: ChunkPos) -> (ChunkManager, LightMap) {
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk {
        pos,
        blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
    });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    (chunks, light)
}

/// One chunk's light landing, as the Light arm of
/// `collect_worker_results` lands it, and every mesh job that queues.
///
/// `old_rule` queues by `neighbourhood_settled` alone, which is the rule
/// `neighbourhood_lit` replaced, written out here as a record of it;
/// the new rule goes through `queue_settled`, the function the frame
/// loop calls. The workers are taken to mesh everything queued at once,
/// so each entry popped is one mesh job.
#[allow(clippy::too_many_arguments)]
fn land_light(
    pos: ChunkPos,
    old_rule: bool,
    centre: ChunkPos,
    chunks: &ChunkManager,
    light: &mut LightMap,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    jobs: &mut HashMap<ChunkPos, usize>,
) {
    let mut newly_lit: Vec<ChunkPos> = light.load_chunk(chunks, pos).into_iter().collect();
    newly_lit.push(pos);
    for (dx, dz) in NEIGHBOUR_OFFSETS {
        newly_lit.push(ChunkPos::new(pos.x + dx, pos.z + dz));
    }
    if old_rule {
        for p in newly_lit {
            if chunks.is_loaded(p) && light.is_lit(p) && chunks.neighbourhood_settled(p, centre) {
                mark_dirty(dirty, dirty_set, p);
            }
        }
    } else {
        queue_settled(newly_lit, chunks, light, dirty, dirty_set, centre);
    }
    while let Some(p) = dirty.pop_front() {
        if dirty_set.remove(&p).is_some() {
            *jobs.entry(p).or_default() += 1;
        }
    }
}

/// **A streamed chunk is meshed once, not once per neighbour that lights
/// after it.**
///
/// Streaming played out on a disc of chunks: they arrive nearest first,
/// each is loaded the moment it arrives, and the light workers hand
/// their results back a few arrivals late and not in order. What is
/// counted is mesh jobs -- a count, so it says the same thing on a
/// machine that is compiling something else.
#[test]
fn a_streamed_chunk_is_meshed_once_rather_than_once_per_neighbour_lit_after_it() {
    let radius = 5;
    let centre = ChunkPos::new(0, 0);
    let probe = ChunkManager::new(radius);
    let mut arrivals: Vec<ChunkPos> = (-radius..=radius)
        .flat_map(|dz| (-radius..=radius).map(move |dx| (dx, dz)))
        .filter(|&(dx, dz)| probe.inside(dx, dz))
        .map(|(dx, dz)| ChunkPos::new(dx, dz))
        .collect();
    arrivals.sort_by(|a, b| chunk_distance(*a, centre).total_cmp(&chunk_distance(*b, centre)));

    let stream = |old_rule: bool| -> HashMap<ChunkPos, usize> {
        let mut chunks = ChunkManager::new(radius);
        let mut light = LightMap::new();
        let (mut dirty, mut dirty_set, mut jobs) = (VecDeque::new(), MeshQueueSet::new(), HashMap::new());
        let mut in_flight: Vec<ChunkPos> = Vec::new();
        let mut seed = 0x2545_F491u32;
        for &pos in &arrivals {
            chunks.insert(Chunk { pos, blocks: vec![BLOCK_AIR; CHUNK_VOLUME] });
            in_flight.push(pos);
            // Three jobs behind, and whichever of the oldest three a
            // worker happens to finish first.
            if in_flight.len() > 3 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let done = in_flight.remove(seed as usize % 3);
                land_light(done, old_rule, centre, &chunks, &mut light, &mut dirty, &mut dirty_set, &mut jobs);
            }
        }
        for done in in_flight {
            land_light(done, old_rule, centre, &chunks, &mut light, &mut dirty, &mut dirty_set, &mut jobs);
        }
        jobs
    };

    let before: usize = stream(true).values().sum();
    let after = stream(false);
    let total: usize = after.values().sum();
    println!("[stream] {} chunks: {before} mesh jobs by neighbours loaded, {total} by neighbours lit", arrivals.len());
    assert_eq!(after.len(), arrivals.len(), "a chunk was never meshed at all");
    assert!(
        after.values().all(|&n| n == 1),
        "a chunk was meshed more than once with every neighbour lit: {:?}",
        after.iter().filter(|(_, &n)| n > 1).collect::<Vec<_>>()
    );
    assert!(before > total, "the old rule wasted nothing on this stream, so the test proves nothing");
}

/// A square of loaded chunks around the origin, each already meshed
/// at whatever level it deserves from where the player starts.
fn a_settled_world(
    radius: i32,
    player: ChunkPos,
    lod: i32,
) -> (ChunkManager, HashMap<ChunkPos, Detail>) {
    let mut chunks = ChunkManager::new(radius);
    let mut chunk_lod = HashMap::new();
    for x in -radius..=radius {
        for z in -radius..=radius {
            let pos = ChunkPos::new(x, z);
            chunks.insert(Chunk {
                pos,
                blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
            });
            chunk_lod.insert(
                pos,
                Detail {
                    level: crate::engine::lod::level_at(chunk_distance(pos, player), lod, 0),
                    skyline: 0,
                    relief: crate::engine::lod::stones_at(
                        chunk_distance(pos, player),
                        crate::engine::lod::RELIEF_CHUNKS,
                        crate::engine::lod::StoneDetail::Full,
                    ),
                    see_through: true,
                    insides: crate::engine::lod::crowns_keep_insides_at(chunk_distance(pos, player), true),
                    blades: crate::engine::meadow::Density::Off,
                    season: None,
                    year: None,
                },
            );
        }
    }
    (chunks, chunk_lod)
}

#[test]
fn walking_a_chunk_re_meshes_only_what_crossed_a_detail_threshold() {
    // **The cost of the feature while the player is moving**, and
    // the answer has to be "a ring, not the world". Every chunk on
    // screen is a candidate for a different level every time the
    // player crosses a chunk boundary; queueing all of them would be
    // eighteen hundred re-meshes for a step, which no budget can
    // hide.
    let lod = 10;
    let start = ChunkPos::new(0, 0);
    let (chunks, mut chunk_lod) = a_settled_world(14, start, lod);

    let mut dirty = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    let mut versions = HashMap::new();
    restripe_detail_levels(
        false,
        &chunks,
        ChunkPos::new(1, 0),
        lod,
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
        Vegetation::NONE,
        &mut chunk_lod,
        &mut versions,
        &mut dirty,
        &mut dirty_set,
    );

    assert!(
        !dirty.is_empty(),
        "a step of a whole chunk moved nothing across a threshold"
    );
    assert!(
        dirty.len() < chunks.loaded_count() / 8,
        "{} of {} chunks were re-meshed for one chunk of walking",
        dirty.len(),
        chunks.loaded_count()
    );
    // Nearest first: the chunks that just came *into* detail are the
    // ones the player is walking at.
    let distances: Vec<f32> = dirty
        .iter()
        .map(|pos| chunk_distance(*pos, ChunkPos::new(1, 0)))
        .collect();
    assert!(
        distances.windows(2).all(|w| w[0] <= w[1]),
        "the queue is not in nearest-first order: {distances:?}"
    );
    // And every one of them is stale as far as an in-flight job is
    // concerned, or a coarse mesh could land on top of a fine one.
    for pos in &dirty {
        assert_eq!(versions.get(pos), Some(&1), "{pos:?} kept its version");
    }
}

#[test]
fn standing_still_on_a_threshold_re_meshes_nothing_at_all() {
    // **The dithering the hysteresis exists to stop, seen from the
    // outside.** A player standing where the first band begins moves
    // a few centimetres and the scan runs again; if it queued the
    // ring every time, the horizon would rebuild for ever and the
    // mesh queue would never empty.
    let lod = 10;
    let player = ChunkPos::new(0, 0);
    let (chunks, mut chunk_lod) = a_settled_world(12, player, lod);

    let mut dirty = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    let mut versions = HashMap::new();
    // The same position, twice, and then one chunk back and forth
    // across the line -- which is what a player walking a boundary
    // actually does.
    for step in [player, player, ChunkPos::new(0, 0)] {
        restripe_detail_levels(
            false,
            &chunks,
            step,
            lod,
            crate::engine::lod::RELIEF_CHUNKS,
            crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
            Vegetation::NONE,
            &mut chunk_lod,
            &mut versions,
            &mut dirty,
            &mut dirty_set,
        );
    }
    assert!(
        dirty.is_empty(),
        "{} chunks queued for a player who has not moved",
        dirty.len()
    );
}

#[test]
fn turning_the_setting_off_brings_the_whole_world_back_to_full_detail() {
    // The row is in the settings screen, so it can be changed with a
    // world on screen -- and what it has to do then is re-mesh
    // everything that was coarse, not wait for the player to walk
    // past it.
    let lod = 10;
    let player = ChunkPos::new(0, 0);
    let (chunks, mut chunk_lod) = a_settled_world(14, player, lod);
    let coarse = chunk_lod.values().filter(|built| built.level > 0).count();
    assert!(coarse > 100, "the fixture has no coarse chunks in it");

    let mut dirty = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    let mut versions = HashMap::new();
    restripe_detail_levels(
        false,
        &chunks,
        player,
        0,
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
        Vegetation::NONE,
        &mut chunk_lod,
        &mut versions,
        &mut dirty,
        &mut dirty_set,
    );
    assert_eq!(dirty.len(), coarse, "not every coarse chunk was queued");
}

#[test]
fn a_chunk_that_falls_out_of_range_takes_its_detail_level_with_it() {
    // A level is a fact about a *loaded* chunk. Leaving stale
    // entries behind would be a map that grows for as long as the
    // session does, and worse: a chunk that came back would be
    // meshed at the level it had two hundred blocks ago.
    let lod = 10;
    let (mut chunks, mut chunk_lod) = a_settled_world(4, ChunkPos::new(0, 0), lod);
    let gone = ChunkPos::new(4, 4);
    chunks.unload(gone);

    let mut dirty = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    let mut versions = HashMap::new();
    restripe_detail_levels(
        false,
        &chunks,
        ChunkPos::new(0, 0),
        lod,
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
        Vegetation::NONE,
        &mut chunk_lod,
        &mut versions,
        &mut dirty,
        &mut dirty_set,
    );
    assert!(!chunk_lod.contains_key(&gone));
}

#[test]
fn a_mountain_goes_coarse_nearer_than_the_meadow_beside_it() {
    // Two chunks seven out, both meshed fine. Then one of them turns
    // out to be a mountain -- as the dispatch would record it -- and
    // the scan, from the same spot, has to queue that one and only
    // that one. From the recorded skyline: the chunks here are all
    // air, so a scan that asked the chunk would see a meadow.
    let lod = 10;
    let player = ChunkPos::new(0, 0);
    let (chunks, mut chunk_lod) = a_settled_world(12, player, lod);
    let (meadow, mountain) = (ChunkPos::new(7, 0), ChunkPos::new(0, 7));
    assert_eq!(chunk_lod[&meadow].level, 0);
    assert_eq!(chunk_lod[&mountain].level, 0);
    chunk_lod.get_mut(&mountain).unwrap().skyline = crate::engine::lod::TALL_SKYLINE;

    let mut dirty = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    let mut versions = HashMap::new();
    restripe_detail_levels(
        false,
        &chunks,
        player,
        lod,
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
        Vegetation::NONE,
        &mut chunk_lod,
        &mut versions,
        &mut dirty,
        &mut dirty_set,
    );
    assert_eq!(
        dirty.iter().copied().collect::<Vec<_>>(),
        vec![mountain],
        "the scan did not single out the mountain"
    );
}

/// The fix for "breaking a block leaves a hole for a second": an
/// edited chunk must be meshed before a backlog of streamed terrain,
/// not after it.
#[test]
fn an_edited_chunk_is_meshed_before_a_backlog_of_streamed_terrain() {
    let edited = ChunkPos::new(0, 0);
    let (mut chunks, light) = world_with_one_chunk(edited);

    // A long queue of ordinary streaming work, all of it loaded so
    // none of it gets skipped.
    let mut dirty = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    for i in 1..60 {
        let pos = ChunkPos::new(i, 0);
        chunks.insert(Chunk {
            pos,
            blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
        });
        mark_dirty(&mut dirty, &mut dirty_set, pos);
    }

    // Then the player breaks a block.
    let mut urgent = VecDeque::new();
    mark_urgent(&mut urgent, &mut dirty_set, edited);

    let mut mesher = mesher::Mesher::new(crate::engine::texture::FaceLayers::empty_for_test(), 2);
    let mut stats = DebugStats::default();
    dispatch_meshing(
        &mut urgent,
        &mut dirty,
        &mut dirty_set,
        &HashMap::new(),
        &mut mesher,
        &chunks,
        &light,
        ChunkPos::new(0, 0),
        // Detail levels off: these three are about the queue, and a
        // chunk arriving coarse would be a second thing under test.
        0,
        crate::engine::lod::Quality::Normal,
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
        Vegetation::NONE,
        &mut HashMap::new(),
        8.0,
        &mut stats,
    );

    // Whatever else got dispatched, the edited chunk must be among
    // the first results rather than 60 chunks later.
    let mut seen = Vec::new();
    for _ in 0..300 {
        mesher.drain(edited);
        while let Some(finished) = mesher.take_pending() {
            if let mesher::Finished::Mesh {
                pos, cache, buffers, ..
            } = finished
            {
                seen.push(pos);
                mesher.recycle(cache, buffers);
            }
        }
        if !seen.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        seen.first(),
        Some(&edited),
        "the edited chunk should be meshed first, got {seen:?}"
    );
}

/// Dispatches the one chunk of `world_with_one_chunk` at the given
/// lines and waits for its mesh: what the renderer would be handed,
/// and what the chunk was recorded as.
fn mesh_one_chunk_at(relief_chunks: i32, leaf_chunks: i32) -> (crate::engine::mesh::MeshBuffers, Detail) {
    let pos = ChunkPos::new(0, 0);
    let (chunks, light) = world_with_one_chunk(pos);
    let mut dirty = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    mark_dirty(&mut dirty, &mut dirty_set, pos);
    let mut mesher = mesher::Mesher::new(crate::engine::texture::FaceLayers::empty_for_test(), 1);
    let mut chunk_lod = HashMap::new();
    dispatch_meshing(
        &mut VecDeque::new(),
        &mut dirty,
        &mut dirty_set,
        &HashMap::new(),
        &mut mesher,
        &chunks,
        &light,
        pos,
        0,
        crate::engine::lod::Quality::Normal,
        relief_chunks,
        leaf_chunks,
        Vegetation::NONE,
        &mut chunk_lod,
        1000.0,
        &mut DebugStats::default(),
    );
    for _ in 0..600 {
        mesher.drain(pos);
        if let Some(mesher::Finished::Mesh { buffers, .. }) = mesher.take_pending() {
            return (*buffers, chunk_lod[&pos]);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the chunk was never meshed");
}

#[test]
fn at_solid_everywhere_the_chunk_under_the_player_is_handed_over_with_solid_leaves() {
    // The setting's near end: nothing see-through, not even the
    // canopy over the player's head. What reaches the renderer is the
    // mesh's own flag, and it is what keeps its leaves out of the
    // cut-out pass (`renderer::cutout_range`).
    let (mesh, built) = mesh_one_chunk_at(crate::engine::lod::RELIEF_CHUNKS, 0);
    assert!(mesh.leaves_solid, "a chunk under the player was built see-through at solid everywhere");
    assert!(!built.see_through);
    // ...and the far end changes nothing about the chunk: see-through,
    // as every chunk was meshed before the setting.
    let (mesh, built) = mesh_one_chunk_at(
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
    );
    assert!(!mesh.leaves_solid && built.see_through);
}

#[test]
fn a_relief_distance_of_zero_meshes_the_chunk_under_the_player_with_flat_stones() {
    // "0 = flat quads everywhere", asked of the dispatch rather than
    // of `lod::stones_at` alone: the chunk the player stands in is the
    // one a nearest-first rule would most want to give a thickness.
    let (_, built) = mesh_one_chunk_at(0, crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE);
    assert_eq!(
        built.relief,
        crate::engine::lod::StoneDetail::Flat,
        "the chunk under the player kept its stones' thickness at zero"
    );
    let (_, built) = mesh_one_chunk_at(
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
    );
    assert_eq!(built.relief, crate::engine::lod::StoneDetail::Full);
}

#[test]
fn moving_the_see_through_leaf_line_re_meshes_only_the_chunks_it_moved_past() {
    // A settled world, every chunk see-through as a player who had the
    // setting at "everywhere" would have it. Pulling the line in to six
    // queues exactly the chunks past it -- a chunk of hysteresis out,
    // since they were built see-through -- and leaves the rest alone;
    // putting it back at everywhere from there queues nothing further.
    let start = ChunkPos::new(0, 0);
    let (chunks, mut chunk_lod) = a_settled_world(10, start, 0);
    let mut versions = HashMap::new();
    let mut dirty = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    restripe_detail_levels(
        false,
        &chunks,
        start,
        0,
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
        Vegetation::NONE,
        &mut chunk_lod,
        &mut versions,
        &mut dirty,
        &mut dirty_set,
    );
    assert!(dirty.is_empty(), "nothing moved and {} chunks were queued", dirty.len());

    restripe_detail_levels(
        false,
        &chunks,
        start,
        0,
        crate::engine::lod::RELIEF_CHUNKS,
        6,
        Vegetation::NONE,
        &mut chunk_lod,
        &mut versions,
        &mut dirty,
        &mut dirty_set,
    );
    assert!(!dirty.is_empty(), "pulling the line in queued nothing");
    for pos in &dirty {
        assert!(chunk_distance(*pos, start) >= 7.0, "{pos:?} is inside the line and was queued");
    }
    let past = chunk_lod.keys().filter(|pos| chunk_distance(**pos, start) >= 7.0).count();
    assert_eq!(dirty.len(), past, "some chunks past the line were not queued");
}

#[test]
fn a_chunk_queued_twice_is_only_meshed_once() {
    let pos = ChunkPos::new(0, 0);
    let (chunks, light) = world_with_one_chunk(pos);

    let mut dirty = VecDeque::new();
    let mut urgent = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    // Marked as ordinary work, then promoted by an edit: it now sits
    // in both queues, but must not be meshed twice.
    mark_dirty(&mut dirty, &mut dirty_set, pos);
    mark_urgent(&mut urgent, &mut dirty_set, pos);

    let mut mesher = mesher::Mesher::new(crate::engine::texture::FaceLayers::empty_for_test(), 2);
    let mut stats = DebugStats::default();
    dispatch_meshing(
        &mut urgent,
        &mut dirty,
        &mut dirty_set,
        &HashMap::new(),
        &mut mesher,
        &chunks,
        &light,
        ChunkPos::new(0, 0),
        // Detail levels off: these three are about the queue, and a
        // chunk arriving coarse would be a second thing under test.
        0,
        crate::engine::lod::Quality::Normal,
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
        Vegetation::NONE,
        &mut HashMap::new(),
        8.0,
        &mut stats,
    );
    assert_eq!(mesher.in_flight(), 1, "duplicate queue entry caused extra work");
    assert!(dirty_set.is_empty());
}

#[test]
fn a_mesh_that_comes_back_after_its_chunk_was_unloaded_never_reaches_the_screen() {
    // **The pieces of world standing in the sky past the edge.** A job
    // still on a worker when the player walked the chunk out of range
    // came back with the version it left with -- unloading changes no
    // version -- and went onto the screen, where nothing ever took it
    // off again. See `landing`.
    //
    // Played out with the real workers, in the frame's order: the
    // chunk is meshed, the unload happens while the job is out, and the
    // result is then asked about the way `collect_worker_results` asks.
    // The same fixture left loaded must upload, and with its version
    // bumped must be stale, or this is not reaching the arm at all.
    fn mesh_and_wait(unload_first: bool, bump: bool) -> Landing {
        let pos = ChunkPos::new(3, -2);
        let (mut chunks, mut light) = world_with_one_chunk(pos);
        let (mut urgent, mut dirty, mut dirty_set) = (VecDeque::new(), VecDeque::new(), MeshQueueSet::new());
        let mut versions = HashMap::new();
        mark_dirty(&mut dirty, &mut dirty_set, pos);
        let mut mesher = mesher::Mesher::new(crate::engine::texture::FaceLayers::empty_for_test(), 1);
        dispatch_meshing(
            &mut urgent,
            &mut dirty,
            &mut dirty_set,
            &versions,
            &mut mesher,
            &chunks,
            &light,
            pos,
            0,
            crate::engine::lod::Quality::Normal,
            crate::engine::lod::RELIEF_CHUNKS,
            crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
            Vegetation::NONE,
            &mut HashMap::new(),
            8.0,
            &mut DebugStats::default(),
        );
        assert_eq!(mesher.in_flight(), 1, "the fixture never sent a job");
        // What `request_and_unload` does to a chunk that left the disc.
        if unload_first {
            chunks.unload(pos);
            light.unload_chunk(pos);
        }
        if bump {
            bump_version(&mut versions, pos);
        }
        for _ in 0..400 {
            mesher.drain(pos);
            while let Some(finished) = mesher.take_pending() {
                if let mesher::Finished::Mesh { pos: landed, version, .. } = finished {
                    assert_eq!(landed, pos);
                    return landing(&chunks, &versions, landed, version);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the worker never handed the mesh back");
    }

    assert_eq!(mesh_and_wait(false, false), Landing::Upload, "a loaded, current chunk was not uploaded");
    assert_eq!(mesh_and_wait(false, true), Landing::Stale, "an edited chunk's old mesh was not stale");
    assert_eq!(
        mesh_and_wait(true, false),
        Landing::Evicted,
        "a mesh for a chunk that was unloaded while it was built would have gone on screen"
    );
    // ...and gone is gone, whatever the number says.
    assert_eq!(mesh_and_wait(true, true), Landing::Evicted);
}

#[test]
fn unloaded_chunks_are_dropped_from_the_queue() {
    let (chunks, light) = world_with_one_chunk(ChunkPos::new(0, 0));
    let mut dirty = VecDeque::new();
    let mut urgent = VecDeque::new();
    let mut dirty_set = MeshQueueSet::new();
    mark_dirty(&mut dirty, &mut dirty_set, ChunkPos::new(99, 99));

    let mut mesher = mesher::Mesher::new(crate::engine::texture::FaceLayers::empty_for_test(), 2);
    let mut stats = DebugStats::default();
    dispatch_meshing(
        &mut urgent,
        &mut dirty,
        &mut dirty_set,
        &HashMap::new(),
        &mut mesher,
        &chunks,
        &light,
        ChunkPos::new(0, 0),
        // Detail levels off: these three are about the queue, and a
        // chunk arriving coarse would be a second thing under test.
        0,
        crate::engine::lod::Quality::Normal,
        crate::engine::lod::RELIEF_CHUNKS,
        crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
        Vegetation::NONE,
        &mut HashMap::new(),
        8.0,
        &mut stats,
    );
    assert_eq!(mesher.in_flight(), 0, "meshed a chunk that isn't loaded");
}
