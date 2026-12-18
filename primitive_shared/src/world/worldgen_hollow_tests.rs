//! The hollow logs the generator lays (`place_deadfall`, `hollow`).

use super::tests::{solid_chunks_in, world_for};
use super::*;
use crate::hollow;

/// Every hollow-log cell of a chunk, as (local x, y, local z, id).
fn hollow_cells(chunk: &Chunk) -> Vec<(usize, usize, usize, BlockId)> {
    let mut out = Vec::new();
    for y in 1..CHUNK_SIZE_Y - 1 {
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let id = chunk.get(lx, y, lz);
                if hollow::is_hollow_log(id) {
                    out.push((lx, y, lz, id));
                }
            }
        }
    }
    out
}

/// The woods a hollow log may be in this biome: its own deadfall's, and the
/// swamp's willow.
fn own_wood(biome: Biome) -> &'static [BlockId] {
    use crate::types::{BLOCK_BIRCH_LOG, BLOCK_FIR_LOG, BLOCK_WILLOW_LOG};
    match biome {
        Biome::BirchForest => &[BLOCK_BIRCH_LOG],
        Biome::Taiga | Biome::Tundra => &[BLOCK_FIR_LOG],
        Biome::Swamp => &[BLOCK_WILLOW_LOG],
        _ => &[BLOCK_LOG],
    }
}

/// Forest chunks of a few seeds, and the hollow cells in them.
fn forest_sample() -> Vec<(WorldGen, Vec<Chunk>)> {
    [11u32, 1337, 90210]
        .into_iter()
        .map(|seed| {
            let gen = world_for(seed, Biome::Forest);
            let chunks = solid_chunks_in(&gen, Biome::Forest, 12);
            (gen, chunks)
        })
        .collect()
}

#[test]
fn generated_hollow_logs_rest_on_ground_in_the_wood_they_lie_in_and_never_in_a_tree() {
    let mut cells = 0;
    let mut runs = 0;
    let mut chunks_seen = 0;
    for (gen, chunks) in forest_sample() {
        for chunk in &chunks {
            chunks_seen += 1;
            let found = hollow_cells(chunk);
            for &(lx, y, lz, id) in &found {
                cells += 1;
                let (gx, gz) = (chunk.pos.x * CHUNK_SIZE_X as i32 + lx as i32, chunk.pos.z * CHUNK_SIZE_Z as i32 + lz as i32);
                assert!(hollow::is_valid(id), "the generator wrote an invented hollow log {id:#06x}");
                let under = chunk.get(lx, y - 1, lz);
                assert!(
                    crate::types::has_full_top(under) && !hollow::is_hollow_log(under),
                    "a hollow log at ({gx}, {y}, {gz}) rests on {} rather than on ground",
                    crate::types::block_name(under)
                );
                let over = chunk.get(lx, y + 1, lz);
                assert!(!crate::wood::is_tree_wood(over), "a tree grows out of the hollow log at ({gx}, {y}, {gz})");
                // The wood of the ground it lies on, within a run's length.
                let woods: Vec<BlockId> = (-4..=4)
                    .flat_map(|d| {
                        let (bx, bz) = if hollow::axis(id) == crate::types::Axis::X { (gx + d, gz) } else { (gx, gz + d) };
                        own_wood(gen.biome_at(bx, bz)).iter().copied()
                    })
                    .collect();
                assert!(
                    woods.contains(&hollow::log_of(id)),
                    "a hollow log at ({gx}, {y}, {gz}) is {} in a wood of {:?}",
                    crate::types::block_name(hollow::log_of(id)),
                    gen.biome_at(gx, gz)
                );
                // A run lies level and along its own axis: the next cell
                // along is the same tube, ground or nothing -- never a tube
                // a step up or down.
                let (ax, az) = if hollow::axis(id) == crate::types::Axis::X { (1, 0) } else { (0, 1) };
                let before = (lx as i32 - ax, lz as i32 - az);
                if (0..CHUNK_SIZE_X as i32).contains(&before.0) && (0..CHUNK_SIZE_Z as i32).contains(&before.1) {
                    let (bx, bz) = (before.0 as usize, before.1 as usize);
                    if !hollow::is_hollow_log(chunk.get(bx, y, bz)) {
                        runs += 1;
                    }
                    for dy in [-1i32, 1] {
                        let other = chunk.get(bx, (y as i32 + dy) as usize, bz);
                        assert!(!hollow::is_hollow_log(other), "a hollow run steps at ({gx}, {y}, {gz})");
                    }
                }
            }
        }
    }
    eprintln!("{cells} hollow cells, {runs} runs begun inside a chunk, in {chunks_seen} forest chunks");
    assert!(chunks_seen >= 24, "only {chunks_seen} forest chunks to look in");
    assert!(cells > 0, "not one hollow log in {chunks_seen} chunks of forest");
    // A walk's find, not the floor of the wood: a run in a few chunks, not
    // one in every second.
    assert!(
        runs * 3 <= chunks_seen,
        "{runs} hollow runs in {chunks_seen} chunks of forest -- every few steps"
    );
}

#[test]
fn a_hollow_log_is_the_same_log_in_every_world_made_from_its_seed() {
    let mut compared = 0;
    for (seed, chunks) in [11u32, 1337, 90210].into_iter().zip(forest_sample().into_iter().map(|(_, c)| c)) {
        let again = world_for(seed, Biome::Forest);
        for chunk in chunks.iter().filter(|c| !hollow_cells(c).is_empty()) {
            let second = again.generate_chunk(chunk.pos);
            assert_eq!(hollow_cells(chunk), hollow_cells(&second), "the hollow logs of {:?} moved", chunk.pos);
            compared += 1;
        }
    }
    assert!(compared > 0, "no forest chunk had a hollow log to compare");
}

#[test]
fn a_hollow_log_the_generator_lays_in_a_pool_is_full_of_the_pool_and_has_nowhere_to_run() {
    let mut in_pools = 0;
    let mut chunks_seen = 0;
    for seed in [11u32, 1337, 90210, 4242] {
        let gen = world_for(seed, Biome::Swamp);
        for chunk in solid_chunks_in(&gen, Biome::Swamp, 10) {
            chunks_seen += 1;
            let held = crate::held::generated(&chunk);
            for (lx, y, lz, id) in hollow_cells(&chunk) {
                let level = crate::held::level_at(&held, Chunk::index(lx, y, lz) as u32);
                let (ax, az) = if hollow::axis(id) == crate::types::Axis::X { (1, 0) } else { (0, 1) };
                let ends: Vec<BlockId> = [-1i32, 1]
                    .into_iter()
                    .filter_map(|side| {
                        let (x, z) = (lx as i32 + ax * side, lz as i32 + az * side);
                        ((0..CHUNK_SIZE_X as i32).contains(&x) && (0..CHUNK_SIZE_Z as i32).contains(&z))
                            .then(|| chunk.get(x as usize, y, z as usize))
                    })
                    .collect();
                if level == 0 {
                    // Dry: no water at an open end to come in.
                    assert!(
                        ends.iter().all(|&end| !crate::types::is_liquid(end)),
                        "a dry hollow log at ({lx}, {y}, {lz}) of {:?} has water at an open end",
                        chunk.pos
                    );
                    continue;
                }
                in_pools += 1;
                assert_eq!(level, crate::fluid::SOURCE_DEPTH, "a log in a pool is not full");
                // Level with the pool: every open end in the chunk is the
                // pool's own full water or ground, never air for the core to
                // run out into -- which is what makes it water at rest
                // (`a_full_hollow_log_in_a_full_pool_is_water_at_rest_and_never_writes_a_cell`
                // on the server).
                for &end in &ends {
                    assert!(
                        (crate::held::is_plain_water(end) && crate::fluid::depth(end) == crate::fluid::SOURCE_DEPTH)
                            || crate::types::is_collidable(end),
                        "a full hollow log at ({lx}, {y}, {lz}) of {:?} has {} at an open end",
                        chunk.pos,
                        crate::types::block_name(end)
                    );
                }
                assert!(crate::types::has_full_top(chunk.get(lx, y - 1, lz)), "a log in a pool is not on the bed");
            }
        }
    }
    eprintln!("{in_pools} hollow log cells in pools in {chunks_seen} chunks of swamp");
    assert!(in_pools > 0, "not one hollow log lies in a pool in {chunks_seen} chunks of swamp");
}

/// "Полые брёвна под собой создают блок земли и не лежат на плавных
/// переходах": a hollow log laid on a column the slope cuts a lip into used
/// to keep the whole block under it -- dead turf, so a dirt plinth with the
/// ramp going past. Now every one of those lies in the lip's own cell, on the
/// whole block beneath, and each one on a column with no lip still lies on
/// it as before.
#[test]
fn a_hollow_log_on_a_slope_lies_in_the_slope_and_not_on_a_plinth_of_earth() {
    let mut settled = 0;
    for (gen, chunks) in forest_sample() {
        assert!(gen.scale.landformed(), "the sample is not of a scale that lays lips");
        for chunk in &chunks {
            let (origin_x, origin_z) = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
            let columns = ColumnCache::build(&gen, origin_x, origin_z);
            for (lx, y, lz, _) in hollow_cells(chunk) {
                let (x, z) = (lx as i32, lz as i32);
                let column = columns.at(x, z);
                if column.height < column.water + 1 {
                    continue;
                }
                if gen.lipped(&columns, (origin_x, origin_z), x, z) {
                    settled += 1;
                    assert_eq!(
                        y as i32, column.height,
                        "a hollow log at ({}, {y}, {}) sits on its lip column's ground instead of in it",
                        origin_x + x, origin_z + z
                    );
                } else {
                    assert_eq!(y as i32, column.height + 1, "a hollow log off the slope moved at ({}, {}) ", origin_x + x, origin_z + z);
                }
            }
        }
    }
    assert!(settled > 0, "no hollow log in the sample lies on a slope, so this proved nothing");
}
