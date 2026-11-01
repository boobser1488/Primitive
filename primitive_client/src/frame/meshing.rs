//! Chunks from arrival to the GPU: the budget a frame gives streaming,
//! requesting and unloading, the detail level each chunk is meshed at,
//! dispatching the mesher and collecting what it made, and integrating
//! arrived chunks into the world.
//!
//! Results are handled nearest the player first, so the chunk someone
//! just edited is never starved; and every phase has a slice of the
//! frame, because an unbudgeted phase is one that lands forty chunks in
//! one frame and stutters. `frame::streaming` is the phase that calls
//! these in their order.

use crate::*;

/// How much of this frame chunk streaming may take.
///
/// The configured budgets are milliseconds of *main-thread* work per
/// frame -- 3 for integrating arrived chunks, 4 for handing chunks to
/// the mesher. On a 60 Hz frame that pair is nearly half of it, and
/// terrain arriving while the player walks turned into a visible hitch
/// every few frames.
///
/// Capping them at a share of the frame the machine is actually
/// achieving keeps the hitch proportional to the frame instead of
/// fixed. On a fast machine it also *raises* throughput: two hundred
/// small slices a second is more work than sixty large ones.
///
/// While the world is still loading the cap is off. There is nothing to
/// be smooth for yet, and the full budget is what gets the player into
/// the world sooner.
pub(crate) fn streaming_budget(configured_ms: f32, frame_seconds: f32, world_ready: bool) -> f32 {
    /// Share of a frame streaming may spend.
    const SHARE: f32 = 0.30;
    /// ...but never so little that streaming stops making progress on a
    /// machine running at three hundred frames a second.
    const FLOOR_MS: f32 = 0.5;

    if !world_ready {
        return configured_ms;
    }
    configured_ms.min((frame_seconds * 1000.0 * SHARE).max(FLOOR_MS))
}

/// Asks for anything newly in range (batched into one message) and drops
/// whatever fell out of range.
pub(crate) fn request_and_unload(
    chunks: &mut ChunkManager,
    light: &mut LightMap,
    net: &network::NetworkHandle,
    player: &Player,
    now: Instant,
    graphics: &mut GraphicsState,
    debug_stats: &mut DebugStats,
) {
    let player_chunk = ChunkManager::chunk_for_world_pos(player.position.x, player.position.z);
    let (to_request, to_unload) = chunks.update(player_chunk, now);

    for batch in to_request.chunks(MAX_REQUEST_BATCH) {
        net.send(ClientMessage::RequestChunks(batch.to_vec()));
        debug_stats.network_messages_out_this_second += 1;
    }

    for pos in to_unload {
        chunks.unload(pos);
        light.unload_chunk(pos);
        graphics.drop_chunk_mesh(pos);
    }
}

pub(crate) fn respawn_gate(chunks: &ChunkManager, x: f64, z: f64, world_ready: &mut bool) {
    *world_ready = chunks.is_area_ready(ChunkManager::chunk_for_world_pos(x, z));
}

/// Which chunks are waiting to be meshed, and which of them are waiting
/// on the *urgent* queue.
///
/// A set would do for the first question, and that is what this was.
/// The second question is the one that cost: promoting a chunk that is
/// already queued has to know whether it is already in `urgent`, and
/// asking a `VecDeque` costs a scan of it. That is fine at the handful
/// of edits a player makes by hand and stops being fine the moment
/// something in the world edits blocks on its own -- a tick of flowing
/// water is dozens of changes across a dozen chunks, each one scanning
/// a queue the others are filling. Quadratic, in the frame loop, and
/// invisible until there is a flood on screen.
///
/// So the answer is carried instead of searched for: `true` means "this
/// position is in the urgent deque". The invariant is exactly that, and
/// it holds because the flag is set only when something is pushed and
/// cleared only by removing the entry outright.
pub(crate) type MeshQueueSet = HashMap<ChunkPos, bool>;

pub(crate) fn mark_dirty(dirty: &mut VecDeque<ChunkPos>, dirty_set: &mut MeshQueueSet, pos: ChunkPos) {
    if let std::collections::hash_map::Entry::Vacant(slot) = dirty_set.entry(pos) {
        slot.insert(false);
        dirty.push_back(pos);
    }
}

/// What becomes of a mesh a worker hands back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Landing {
    /// Built from the chunk as it still is: onto the screen.
    Upload,
    /// Built from an older copy of a chunk that is still loaded: thrown
    /// away, and the chunk queued again.
    Stale,
    /// Built for a chunk that has since been unloaded: thrown away, and
    /// nothing queued.
    Evicted,
}

/// Decides what a finished mesh is, before anything is uploaded.
///
/// **A chunk unloaded while its mesh was being built used to come back
/// onto the screen and stay there for good.** The version is the only
/// thing this used to ask, and unloading a chunk does not change its
/// version -- so a job still on a worker when `request_and_unload` let the
/// chunk go landed with a matching number and went into the renderer's
/// map. Nothing ever took it out again: the unload had already happened,
/// and it only ever visits chunks the manager still holds. What stood
/// there was a piece of the world past the edge of the streamed disc,
/// with no chunk behind it and nothing to replace it until the player came
/// back that way. The fog culls everything past its end, so with the fog
/// on it could not be seen; with the fog off it was exactly what the
/// report photographed: things standing in the sky beyond where the world
/// ends.
///
/// Asked here rather than prevented at the unload, and that was weighed:
///
/// * **Bumping the version on unload** would make the late mesh `Stale`
///   and throw it away too. It also queues the position again for a chunk
///   nobody holds -- which `dispatch_meshing` skips -- and when the chunk
///   comes back before its light has, the queued job meshes it lit as open
///   sky. Two paths through the stale arm for one fact it was not written
///   about.
/// * **Not drawing meshes past the disc in `render`** hides the picture
///   and keeps the leak: every one of them holds its space in the arena
///   for the rest of the session, and a trail of them grows behind a
///   player on a raft.
///
/// Evicted before stale: a chunk that is gone is gone whatever its number
/// says.
pub(crate) fn landing(chunks: &ChunkManager, versions: &HashMap<ChunkPos, u64>, pos: ChunkPos, version: u64) -> Landing {
    if !chunks.is_loaded(pos) {
        return Landing::Evicted;
    }
    if versions.get(&pos).copied().unwrap_or(0) != version {
        return Landing::Stale;
    }
    Landing::Upload
}

/// Bumps a chunk's version. Anything already being meshed for it is now
/// stale and will be discarded when it comes back.
pub(crate) fn bump_version(versions: &mut HashMap<ChunkPos, u64>, pos: ChunkPos) {
    *versions.entry(pos).or_insert(0) += 1;
}

/// Same, but for chunks the player just edited: they go on the urgent
/// queue, which is drained first.
pub(crate) fn mark_urgent(
    urgent: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    pos: ChunkPos,
) {
    // Already on the urgent queue: nothing to do. Otherwise it goes on,
    // whether it was queued as ordinary work (promoted -- the stale
    // entry in `dirty` is skipped when it comes up, because the set no
    // longer holds the position by then) or not queued at all.
    let already_urgent = dirty_set.entry(pos).or_insert(false);
    if !*already_urgent {
        *already_urgent = true;
        urgent.push_back(pos);
    }
}

/// What a chunk's mesh lays over its blocks that the blocks do not say: the
/// turf's blades (`engine::meadow`) and which of its flowers are in flower
/// (`types::is_in_bloom`).
///
/// **One value, carried beside the stones' and the leaves' lines**, because
/// it changes a chunk's mesh without moving it across any line: a player who
/// steps the grass row, or a world that turns from spring to summer, has
/// chunks whose level, stones and canopy are all what they were and whose
/// mesh is not. `restripe_detail_levels` compares what a chunk was built with
/// against this and queues the ones that differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Vegetation {
    /// How thick the world's meadow grows (`Welcome::grass`), chosen when
    /// the world was made.
    pub blades: crate::engine::meadow::Density,
    /// How far out the player draws it (`ClientSettings::grass_reach`).
    /// Both halves in the key, because either one changed rebuilds the
    /// chunks inside the line and nothing else.
    pub reach: crate::engine::meadow::Reach,
    /// The season the flowers are drawn in, or `None` for every flower in
    /// flower -- the tools' and the tests' world.
    pub season: Option<primitive_shared::season::Season>,
    /// The day of the year the turf and the crowns are drawn on
    /// (`engine::year`), or `None` for summer's pictures everywhere. **Every
    /// chunk, coarse ones too**, unlike the blades and the flowers: a wood on
    /// the horizon is as bare in January as the one the player stands in.
    pub year: Option<crate::engine::year::YearKey>,
}

impl Vegetation {
    /// No blades and every flower out: the world as the mesher drew it
    /// before either existed.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) const NONE: Vegetation =
        Vegetation { blades: crate::engine::meadow::Density::Off, reach: crate::engine::meadow::Reach::Off, season: None, year: None };
}

/// What the detail scan was last run for (`frame::streaming::mesh`): the
/// player's chunk, the coarse line and its quality, the stones' and the
/// canopy's lines and what grows over the ground. A scan runs again when
/// any of it changes.
pub(crate) type LodKey = (ChunkPos, i32, crate::engine::lod::Quality, (i32, i32, Vegetation));

/// What the mesh of a chunk on screen was built at, and the skyline that
/// decided it -- a mountain's bands start nearer (`lod::band_start`), so
/// the level alone is not enough to say whether it still holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Detail {
    pub(crate) level: u8,
    pub(crate) skyline: i32,
    /// How much thickness its stones were given (`lod::stones_at`). A line
    /// of its own rather than a level -- two lines now -- because it
    /// coarsens nothing, and both are much nearer than the first band.
    pub(crate) relief: crate::engine::lod::StoneDetail,
    /// Whether its canopy was built see-through, with the insides of its
    /// crowns (`lod::leaves_see_through_at`). Another line of its own, for
    /// `relief`'s reason, and recorded for coarse chunks too so a chunk
    /// coming back to full detail is judged against what it last was.
    pub(crate) see_through: bool,
    /// Whether a see-through canopy kept the insides of its crowns
    /// (`lod::crowns_keep_insides_at`). A line of its own for `relief`'s
    /// reason; meaningless for a shell, which never has them.
    pub(crate) insides: bool,
    /// The blades it was given (`Off` past the player's blade line or in a
    /// coarse chunk) and the season its flowers were drawn in.
    pub(crate) blades: crate::engine::meadow::Density,
    pub(crate) season: Option<primitive_shared::season::Season>,
    /// The day of the year its turf and crowns were drawn on.
    pub(crate) year: Option<crate::engine::year::YearKey>,
}

/// `PRIMITIVE_MEADOW=off|sparse|thick|lush`: the world's meadow, overridden.
///
/// **A hook rather than a world made four times**, for the reason every
/// switch in `CLAUDE.md` is one: the cost of each thickness was measured by
/// running one binary once a step, and since the thickness became the
/// world's (`Welcome::grass`) the only other way to change it is the
/// new-world form -- which a phone cannot be made to tap.
pub(crate) fn meadow_override() -> Option<crate::engine::meadow::Density> {
    use crate::engine::meadow::Density;
    let raw = std::env::var("PRIMITIVE_MEADOW").ok()?;
    let density = match raw.trim() {
        "off" | "0" => Density::Off,
        "sparse" | "1" => Density::Sparse,
        "thick" | "2" => Density::Thick,
        "lush" | "3" => Density::Lush,
        other => {
            eprintln!("PRIMITIVE_MEADOW={other} is none of off, sparse, thick, lush; ignored");
            return None;
        }
    };
    println!("[opt] meadow={density:?} (PRIMITIVE_MEADOW), whatever the world says");
    Some(density)
}

/// What blades a chunk `distance` away is given at the world's density and
/// the player's reach, knowing what it was built with. See
/// `meadow::meshes_blades_at`.
pub(crate) fn blades_at(distance: f32, wanted: Vegetation, built: crate::engine::meadow::Density) -> crate::engine::meadow::Density {
    // "Currently in" means "built with blades of any step": a step changed
    // under a chunk inside the line keeps it inside while its mesh catches up.
    if crate::engine::meadow::meshes_blades_at(distance, wanted.reach, built != crate::engine::meadow::Density::Off) {
        wanted.blades
    } else {
        crate::engine::meadow::Density::Off
    }
}

/// How far a chunk is from the player's, in chunks.
///
/// One definition, used by the scan below and by the dispatch that
/// submits the job: two expressions of "how far away is it" that drifted
/// apart would show as a ring of chunks rebuilding every frame, each
/// side insisting the other had the level wrong.
pub(crate) fn chunk_distance(pos: ChunkPos, player_chunk: ChunkPos) -> f32 {
    let dx = (pos.x - player_chunk.x) as f32;
    let dz = (pos.z - player_chunk.z) as f32;
    (dx * dx + dz * dz).sqrt()
}

/// Re-levels the world around a player who has moved, queueing whatever
/// now wants a different mesh.
///
/// **Through the ordinary dirty queue, deliberately.** A ring of chunks
/// crossing a threshold together is exactly the kind of burst
/// `mesh_budget_ms` exists to spread out, and giving detail levels a
/// path of their own would be a second budget to get wrong. What the
/// player sees is the horizon sharpening over a second or so as they
/// walk toward it, which is what it should look like.
///
/// The version bump is what makes this safe against a player who turns
/// around: a job for the level we no longer want is already in flight,
/// and this is the same machinery that throws away a mesh overtaken by
/// an edit. Without it, the coarse mesh could land *after* the fine one
/// and the chunk would stay blurred until something else disturbed it.
// Eight, and the eighth is the flag below. Gathering them into a struct
// would be a struct with one caller, built at the call site out of the
// same eight values -- see `dispatch_meshing` beside it, which carries
// thirteen for the same reason: these are the things the function needs
// and every one of them is decided somewhere else.
#[allow(clippy::too_many_arguments)]
pub(crate) fn restripe_detail_levels(
    // Whether the *quality* changed rather than the player moving. A
    // quality change moves no chunk across a threshold and yet changes
    // what every coarse chunk is made of, so it is the one case where a
    // chunk whose level is unchanged still has to be rebuilt.
    quality_changed: bool,
    chunks: &ChunkManager,
    player_chunk: ChunkPos,
    lod_chunks: i32,
    // The two lines the player moves: `ClientSettings::relief_chunks` and
    // `ClientSettings::transparent_leaves_chunks`. A changed setting needs
    // no flag of its own, unlike the quality: it moves chunks across its
    // line, and the comparison below finds exactly those.
    relief_chunks: i32,
    leaf_chunks: i32,
    // The player's grass step and the season. See `Vegetation`.
    vegetation: Vegetation,
    chunk_lod: &mut HashMap<ChunkPos, Detail>,
    versions: &mut HashMap<ChunkPos, u64>,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
) {
    // A chunk that has fallen out of range is not a level any more, and
    // one that comes back has to be able to arrive without inheriting
    // the level it had two hundred blocks ago.
    chunk_lod.retain(|pos, _| chunks.is_loaded(*pos));

    let mut changed: Vec<(ChunkPos, f32)> = Vec::new();
    for (&pos, built) in chunk_lod.iter() {
        let distance = chunk_distance(pos, player_chunk);
        // **The skyline the chunk was last meshed with, not the one it
        // has now.** Asking the chunk means walking its top section, for
        // every loaded chunk, on every step across a boundary -- on the
        // main thread. And nothing is lost: an edit that moves a skyline
        // queues a remesh, and the dispatch records the new one.
        let start = crate::engine::lod::band_start(lod_chunks, built.skyline);
        let moved = crate::engine::lod::level_at(distance, start, built.level) != built.level;
        // ...and the nearer line where stones lose their thickness
        // (`lod::RELIEF_CHUNKS`), which moves no level and still changes
        // the mesh.
        let relief_moved = crate::engine::lod::stones_at(distance, relief_chunks, built.relief) != built.relief;
        // ...and the see-through canopy's line. **Only for a chunk at full
        // detail**: a coarse chunk's crowns are shells whichever side of it
        // the chunk is, and rebuilding one for a flag its mesh ignores is a
        // remesh for nothing. The dispatch still records the answer, so the
        // chunk is judged correctly the moment it comes back to level 0.
        let leaves_moved = built.level == 0
            && (crate::engine::lod::leaves_see_through_at(distance, leaf_chunks, built.see_through) != built.see_through
                // ...and, inside a see-through canopy, the line past which
                // its crowns lose their insides.
                || (built.see_through
                    && crate::engine::lod::crowns_keep_insides_at(distance, built.insides) != built.insides));
        // **A coarse chunk is rebuilt when the quality changes even
        // though its level did not.** The level says how blocky the
        // ground is; the quality says what else that chunk gives up --
        // its real lighting, its grass -- and neither is visible in the
        // number this loop compares. A fine chunk is not touched: there
        // is nothing about it that the quality has an opinion on.
        // ...and the blades and the flowers (`Vegetation`), for a chunk at
        // full detail: a coarse chunk draws neither, whichever side of the
        // line it is.
        let vegetation_moved = built.level == 0
            && (blades_at(distance, vegetation, built.blades) != built.blades
                || built.season != vegetation.season);
        // ...and the year (`engine::year`), at every level: the key moves at
        // most once a day, and then every chunk with a wood or a meadow in it
        // goes round the dirty queue nearest first, inside the frame's
        // meshing budget, as a player walking into new ground does.
        let year_moved = built.year != vegetation.year;
        if moved || relief_moved || leaves_moved || vegetation_moved || year_moved || (quality_changed && built.level > 0) {
            changed.push((pos, distance));
        }
    }
    // Nearest first. The chunks that just came *into* the fine band are
    // the near ones and the ones the player is walking at; the ones
    // dropping to coarse are behind them and can wait. The queue is a
    // plain FIFO, so this order is the only say we get.
    changed.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
    for (pos, _) in changed {
        bump_version(versions, pos);
        mark_dirty(dirty, dirty_set, pos);
    }
}

/// Fills neighbourhoods for dirty chunks and hands them to the mesher
/// threads.
///
/// The main thread's share of meshing is now just this fill (a few
/// hundred lookups per chunk), so the budget it spends is small and
/// predictable -- which is the point: the old version could not bound
/// its own cost, because a single chunk's mesh exceeded the whole
/// budget and the check only happened between chunks.
///
/// The urgent queue goes first: a chunk the player just edited must not
/// wait behind terrain streaming.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dispatch_meshing(
    urgent: &mut VecDeque<ChunkPos>,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    versions: &HashMap<ChunkPos, u64>,
    mesher: &mut mesher::Mesher,
    chunks: &ChunkManager,
    light: &LightMap,
    player_chunk: ChunkPos,
    lod_chunks: i32,
    // How much a coarse chunk may give up. Passed rather than read from
    // the settings here, for the reason every other number in this
    // signature is: the tests that call this have no settings file.
    lod_quality: crate::engine::lod::Quality,
    // The two lines of `restripe_detail_levels`, passed for the same reason.
    relief_chunks: i32,
    leaf_chunks: i32,
    // ...and what grows over the ground, for the same reason. See
    // `Vegetation`.
    vegetation: Vegetation,
    chunk_lod: &mut HashMap<ChunkPos, Detail>,
    budget_ms: f32,
    debug_stats: &mut DebugStats,
) {
    let started = Instant::now();
    let budget = Duration::from_secs_f32(budget_ms / 1000.0);
    // Don't run far ahead of the workers: queued work that's already
    // stale by the time it's meshed is wasted, and the pooled buffers
    // are finite.
    let max_in_flight = mesher.workers() * 2;

    loop {
        if mesher.in_flight() >= max_in_flight || started.elapsed() >= budget {
            break;
        }
        let Some(pos) = urgent.pop_front().or_else(|| dirty.pop_front()) else {
            break;
        };
        // A position can sit in both queues after being promoted; the
        // set is the authority on whether it still needs work.
        //
        // Taking the entry out is also what clears its urgent flag, and
        // the two cannot get out of step: `dirty` is only ever popped
        // once `urgent` is empty, so nothing popped from it can still be
        // flagged as waiting there.
        if dirty_set.remove(&pos).is_none() {
            continue;
        }
        if chunks.get(pos).is_none() {
            continue; // unloaded while queued
        }

        let version = versions.get(&pos).copied().unwrap_or(0);
        // **Decided here rather than looked up**, so that a chunk
        // arriving on the horizon is built coarse the first time
        // instead of being built fine and then rebuilt. The level it is
        // currently drawn at is what makes the threshold sticky; a
        // chunk nobody has meshed yet has none, and full detail is the
        // right assumption for the one case that matters -- the ground
        // the player is standing on. See `engine::lod::level_at`.
        //
        // After the fill, because the fill is what finds the skyline, and
        // a mountain's bands start nearer than a meadow's
        // (`lod::band_start`).
        let mut cache = mesher.take_cache();
        let filling = ui::debug::cpu_split_on().then(Instant::now);
        cache.fill(pos, chunks, light);
        if let Some(filling) = filling {
            debug_stats.fill_ms_this_second += filling.elapsed().as_secs_f32() * 1000.0;
        }
        // What is in the pit kilns here, which the blocks do not say.
        cache.set_pottery(chunks.pit_pottery_in(pos));
        // ...and the water its holders hold, which the blocks do not say
        // either (`primitive_shared::held`).
        cache.set_held_around(pos, |p| chunks.held_in(p));
        // ...and which chests here have their lid in the frame's hands
        // rather than in this mesh (`ServerMessage::ChestLid`).
        cache.set_swung_lids(chunks.lids_in(pos));
        let skyline = cache.ceiling();
        let level = crate::engine::lod::level_at(
            chunk_distance(pos, player_chunk),
            crate::engine::lod::band_start(lod_chunks, skyline),
            chunk_lod.get(&pos).map_or(0, |built| built.level),
        );
        // Near enough for a stone's thickness to be a pixel, or laid flat. A
        // chunk nobody has meshed yet counts as having it, for the reason a
        // level starts at full detail.
        let relief = crate::engine::lod::stones_at(
            chunk_distance(pos, player_chunk),
            relief_chunks,
            chunk_lod.get(&pos).map_or(crate::engine::lod::StoneDetail::Full, |built| built.relief),
        );
        cache.lay_stones(relief);
        // See-through near, a shell past the player's line; a chunk nobody
        // has meshed counts as see-through, for the stones' reason.
        let see_through = crate::engine::lod::leaves_see_through_at(
            chunk_distance(pos, player_chunk),
            leaf_chunks,
            chunk_lod.get(&pos).is_none_or(|built| built.see_through),
        );
        cache.draw_leaves_solid(!see_through);
        // ...and a see-through crown's inside near, its outside alone past
        // `lod::CROWN_INSIDES_CHUNKS`. A chunk nobody has meshed counts as
        // having it, for the stones' reason.
        let insides = crate::engine::lod::crowns_keep_insides_at(
            chunk_distance(pos, player_chunk),
            chunk_lod.get(&pos).is_none_or(|built| built.insides),
        );
        cache.hollow_crowns(see_through && !insides);
        // The turf's blades inside the player's line, and the flowers in the
        // season they are in. A chunk nobody has meshed counts as having no
        // blades, which is the stricter side of the line's margin.
        let blades = if level == 0 {
            blades_at(
                chunk_distance(pos, player_chunk),
                vegetation,
                chunk_lod.get(&pos).map_or(crate::engine::meadow::Density::Off, |built| built.blades),
            )
        } else {
            crate::engine::meadow::Density::Off
        };
        cache.grow_blades(blades);
        if let Some(season) = vegetation.season {
            cache.in_season(season);
        }
        if let Some(key) = vegetation.year {
            cache.in_year(key, &chunks.trunks_near(pos));
        }
        chunk_lod.insert(pos, Detail { level, skyline, relief, see_through, insides, blades, season: vegetation.season, year: vegetation.year });
        mesher.submit(pos, version, level, lod_quality, cache);
        debug_stats.chunks_meshed_this_second += 1;
    }

    debug_stats.mesh_time_ms_this_second += started.elapsed().as_secs_f32() * 1000.0;
}

/// Uploads whatever the mesher threads finished and returns their
/// buffers to the pool.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_worker_results(
    mesher: &mut mesher::Mesher,
    graphics: &mut GraphicsState,
    chunks: &mut ChunkManager,
    light: &mut LightMap,
    urgent: &mut VecDeque<ChunkPos>,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    versions: &HashMap<ChunkPos, u64>,
    player_chunk: ChunkPos,
    budget_ms: f32,
    debug_stats: &mut DebugStats,
) {
    let started = Instant::now();
    let budget = Duration::from_secs_f32(budget_ms / 1000.0);

    // The channel is emptied whatever happens -- see `Mesher::drain`.
    // What is rationed below is *landing* the results, not receiving
    // them.
    mesher.drain(player_chunk);
    // Chunks whose lighting just landed, plus their neighbours. Each is
    // queued for meshing only once its own neighbourhood has settled --
    // see `ChunkManager::neighbourhood_settled`.
    let mut newly_lit: Vec<ChunkPos> = Vec::new();

    while let Some(finished) = mesher.take_pending() {
        match finished {
            mesher::Finished::Mesh {
                pos,
                version,
                buffers,
                cache,
            } => {
                match landing(chunks, versions, pos, version) {
                    Landing::Upload => {}
                    // Drop a mesh the world has moved past, and queue the
                    // chunk again so it gets a fresh one. Without this a
                    // slower worker's stale result can overwrite a newer
                    // mesh and leave holes where a block was just broken.
                    Landing::Stale => {
                        debug_stats.stale_meshes_discarded += 1;
                        mark_urgent(urgent, dirty_set, pos);
                        mesher.recycle(cache, buffers);
                        continue;
                    }
                    // Nothing to queue: the chunk is gone, and if it comes
                    // back its light landing queues it like any arrival.
                    Landing::Evicted => {
                        debug_stats.stale_meshes_discarded += 1;
                        mesher.recycle(cache, buffers);
                        continue;
                    }
                }

                if buffers.indices.is_empty() {
                    // An all-air chunk still has to drop any stale mesh,
                    // or the blocks you just mined stay on screen.
                    graphics.drop_chunk_mesh(pos);
                } else {
                    graphics.set_chunk_mesh(pos, &buffers);
                }
                // The lids this mesh leaves out change hands now, on the
                // frame it goes on screen. See `ChunkManager::note_meshed_lids`.
                chunks.note_meshed_lids(pos, cache.swung_lids());
                // ...and a felled tree's logs, which the frame draws until
                // this version is the one drawn (`tree_fall`).
                chunks.note_mesh_on_screen(pos, version);
                mesher.recycle(cache, buffers);
            }

            mesher::Finished::Light { pos, data } => {
                // The worker did the isolated pass; the seam
                // reconciliation touches the shared map and stays here.
                if chunks.is_loaded(pos) {
                    for changed in light.insert_packed(chunks, pos, *data) {
                        newly_lit.push(changed);
                    }
                    newly_lit.push(pos);
                    // This chunk's arrival may be the last thing its
                    // neighbours were waiting for.
                    for (dx, dz) in NEIGHBOUR_OFFSETS {
                        newly_lit.push(ChunkPos::new(pos.x + dx, pos.z + dz));
                    }
                    debug_stats.chunks_integrated_this_second += 1;
                }
                let _ = &urgent;
            }
        }

        // After at least one, never before: a frame that landed nothing
        // is a frame the queue grew in, and a queue that only grows is
        // terrain that never arrives. The check is at the bottom of the
        // loop for exactly that reason.
        if started.elapsed() >= budget {
            break;
        }
    }

    queue_settled(newly_lit, chunks, light, dirty, dirty_set, player_chunk);

    debug_stats.upload_time_ms_this_second += started.elapsed().as_secs_f32() * 1000.0;
}

/// Queues meshing only for chunks whose neighbourhood has settled.
/// Meshing a chunk before its neighbours arrive means meshing it again
/// for each one -- which is what made the frame rate sag while terrain
/// streamed in. "Settled" means lit as well as loaded: see
/// [`neighbourhood_lit`].
pub(crate) fn queue_settled(
    newly_lit: Vec<ChunkPos>,
    chunks: &ChunkManager,
    light: &LightMap,
    dirty: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    player_chunk: ChunkPos,
) {
    for pos in newly_lit {
        if chunks.is_loaded(pos) && light.is_lit(pos) && neighbourhood_lit(chunks, light, pos, player_chunk) {
            mark_dirty(dirty, dirty_set, pos);
        }
    }
}

/// Whether a chunk can be meshed once and for all: every neighbour inside
/// the streamed area is loaded **and lit**.
///
/// **`ChunkManager::neighbourhood_settled` asks only for loaded**, and
/// loading and lighting are two moments now: a chunk goes into the world
/// the frame it arrives (`integrate_chunks`), and its light comes back from
/// a worker some frames later, in whatever order the workers finish. A
/// neighbour that is loaded but not yet lit is copied into the fill as full
/// sky (`Neighbourhood::fill`), so a chunk meshed in that gap was built with
/// a seam lit as open sky, certain to be wrong -- and each neighbour's light
/// landing queued it again, because the Light arm pushes all eight
/// neighbours. Up to eight mesh jobs for one chunk, of which only the last
/// was ever kept. `a_streamed_chunk_is_meshed_once_rather_than_once_per_neighbour_lit_after_it`
/// counts them.
///
/// Waiting costs the player nothing they could see: the mesh that survives
/// is the one that would have been built anyway, built on the frame the
/// last neighbour lights instead of being built three times on the way.
///
/// Rejected: keeping the early mesh and refusing the later ones. That
/// leaves the seam lit as sky on screen for good, which is the one thing the
/// later mesh was for.
pub(crate) fn neighbourhood_lit(chunks: &ChunkManager, light: &LightMap, pos: ChunkPos, player_chunk: ChunkPos) -> bool {
    chunks.neighbourhood_settled(pos, player_chunk)
        && NEIGHBOUR_OFFSETS.iter().all(|&(dx, dz)| {
            let neighbour = ChunkPos::new(pos.x + dx, pos.z + dz);
            !chunks.is_loaded(neighbour) || light.is_lit(neighbour)
        })
}

/// Moves arrived chunks into the world, within a per-frame time budget.
///
/// **This is the fix for the freezes.** Receiving a chunk is cheap;
/// integrating one means computing its lighting, which walks 256 columns
/// and flood-fills from every seam and light source. The server streams
/// several chunks per tick, so after any brief stall a whole burst was
/// sitting in the channel and got integrated in a single frame -- tens
/// to hundreds of milliseconds of the game simply not responding.
///
/// Now arrival and integration are separate: the socket is drained
/// eagerly (so the server never sees a stalled reader), and only this
/// step is rationed. The world streams in a few chunks slower; the frame
/// rate stops collapsing.
#[allow(clippy::too_many_arguments)]
pub(crate) fn integrate_chunks(
    arrivals: &mut Arrivals,
    chunks: &mut ChunkManager,
    mesher: &mut mesher::Mesher,
    budget_ms: f32,
    debug_stats: &mut DebugStats,
    // Told about every chunk that goes in, so it can be surveyed on the
    // map's own budget -- see `logic::map::ExploredMap::catch_up`.
    explored: &mut logic::map::ExploredMap,
) {
    let started = Instant::now();
    let budget = Duration::from_secs_f32(budget_ms / 1000.0);

    while let Some(chunk) = arrivals.pop() {
        let pos = chunk.pos;
        explored.note_chunk(pos);

        // Copy the blocks straight out of the arriving chunk, *before*
        // handing it to the world.
        //
        // The obvious-looking alternative -- read them back out of the
        // ChunkManager -- costs a hash lookup per cell, 16,384 of them
        // per chunk. That measured at ~19 ms per chunk and was the whole
        // of the remaining frame-rate sag while terrain streamed in.
        // The chunk goes in and comes back shared, so the worker gets
        // the same packed blocks rather than a copy of them; it decodes
        // them itself, off this thread.
        let shared = chunks.insert(chunk);

        // The pure, expensive half of lighting goes to a worker; the
        // seam reconciliation happens in `collect_worker_results`.
        mesher.submit_lighting(pos, shared);

        if started.elapsed() >= budget {
            break;
        }
    }

    debug_stats.chunk_time_ms_this_second += started.elapsed().as_secs_f32() * 1000.0;
}

#[cfg(test)]
mod streaming_tests {
    use super::streaming_budget;

    #[test]
    fn a_slow_frame_gets_the_whole_configured_budget() {
        // At 60 Hz the configured 3 ms is under the 30% share, so
        // nothing is taken away: the cap is there for fast machines.
        assert_eq!(streaming_budget(3.0, 1.0 / 60.0, true), 3.0);
    }

    #[test]
    fn a_fast_frame_is_not_half_spent_on_terrain() {
        // 200 fps: a 5 ms frame must not hand 3 ms to streaming, or the
        // frame rate is decided by how much terrain happens to be
        // arriving.
        let budget = streaming_budget(3.0, 1.0 / 200.0, true);
        assert!((0.5..3.0).contains(&budget), "{budget}");
        assert!(budget <= 5.0 * 0.31, "{budget} ms is a third of a 5 ms frame");
    }

    #[test]
    fn streaming_never_stops_entirely() {
        // However fast the frames, some progress has to be made, or the
        // world never finishes arriving.
        assert!(streaming_budget(3.0, 1.0 / 2000.0, true) >= 0.5);
    }

    #[test]
    fn loading_a_world_uses_the_full_budget() {
        // Nothing to be smooth for yet, and the player is waiting.
        assert_eq!(streaming_budget(4.0, 1.0 / 300.0, false), 4.0);
    }
}

#[cfg(test)]
mod respawn_gate_tests {
    use super::respawn_gate;
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_STONE, CHUNK_VOLUME};

    fn world_around(centre: ChunkPos) -> ChunkManager {
        let mut chunks = ChunkManager::new(8);
        for dx in -1..=1 {
            for dz in -1..=1 {
                chunks.insert(Chunk {
                    pos: ChunkPos::new(centre.x + dx, centre.z + dz),
                    blocks: vec![BLOCK_STONE; CHUNK_VOLUME],
                });
            }
        }
        chunks
    }

    #[test]
    fn respawning_into_unloaded_ground_makes_the_player_wait_for_it() {
        // **The underground-respawn bug.** Dying far from the spawn
        // point sends you back to chunks that were evicted long ago, and
        // an unloaded chunk reads as air: the physics would run, gravity
        // would take a second or two to bury the player several blocks
        // into the terrain that had not arrived yet, and `escape_solids`
        // only lifts 1.2 of them back out.
        let mut ready = true;
        let chunks = world_around(ChunkPos::new(0, 0));
        // Spawn is a hundred chunks away, where nothing is loaded.
        respawn_gate(&chunks, 1600.0, 1600.0, &mut ready);
        assert!(!ready, "physics would have run over ground that is not there");
    }

    #[test]
    fn respawning_where_the_ground_already_is_does_not_stall_the_player() {
        // The other half: re-arming unconditionally would put a loading
        // screen in front of every death near home, and every anticheat
        // correction, for a world that is already under the player.
        let mut ready = false;
        let chunks = world_around(ChunkPos::new(0, 0));
        respawn_gate(&chunks, 8.0, 8.0, &mut ready);
        assert!(ready, "the ground is loaded and the player was made to wait");
    }

    #[test]
    fn a_hole_in_the_neighbourhood_still_counts_as_not_ready() {
        // The centre chunk alone is not enough -- one step sideways off
        // the spawn block is an unloaded chunk, and the same fall.
        let mut chunks = ChunkManager::new(8);
        chunks.insert(Chunk {
            pos: ChunkPos::new(0, 0),
            blocks: vec![BLOCK_STONE; CHUNK_VOLUME],
        });
        let mut ready = true;
        respawn_gate(&chunks, 8.0, 8.0, &mut ready);
        assert!(!ready);
    }
}

#[cfg(test)]
#[path = "meshing_priority_tests.rs"]
mod meshing_priority_tests;
