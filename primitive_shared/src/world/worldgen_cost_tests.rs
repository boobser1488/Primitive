use super::*;
use std::time::Instant;

#[test]
#[ignore = "a measurement, not an assertion"]
fn where_the_time_goes() {
    let gen = WorldGen::new(1337);
    const CHUNKS: i32 = 12;

    let started = Instant::now();
    let mut columns = 0u32;
    for cx in 0..CHUNKS {
        for cz in 0..CHUNKS {
            let origin_x = cx * CHUNK_SIZE_X as i32;
            let origin_z = cz * CHUNK_SIZE_Z as i32;
            let cache = ColumnCache::build(&gen, origin_x, origin_z);
            columns += 1;
            std::hint::black_box(&cache);
        }
    }
    let column_time = started.elapsed();

    let started = Instant::now();
    for cx in 0..CHUNKS {
        for cz in 0..CHUNKS {
            std::hint::black_box(gen.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    let total = started.elapsed();

    let n = (CHUNKS * CHUNKS) as f64;
    println!(
        "generate_chunk: {:.2} ms/chunk, of which columns {:.2} ms ({:.0}%) over {} caches",
        total.as_secs_f64() * 1000.0 / n,
        column_time.as_secs_f64() * 1000.0 / n,
        100.0 * column_time.as_secs_f64() / total.as_secs_f64(),
        columns,
    );
}

/// **What a chunk with a river bank in it costs**, which is not what
/// `where_the_time_goes` measures: its twelve chunks at the origin are
/// whatever country the seed put there, and a change to the banks of
/// rivers moves nothing in a square with no river in it.
///
/// Forty-eight chunks of seed 1337 that have river water in their
/// middle, found by a sweep that is not timed, each generated cold on a
/// thread of its own -- a fresh thread has no tiles remembered, which is
/// what a player walking into new country costs the server.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture what_a_riverbank_costs
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_a_riverbank_costs() {
    let gen = WorldGen::new(1337);
    let mut chunks = Vec::new();
    'sweep: for step_z in 0..400 {
        for step_x in 0..400 {
            let (gx, gz) = (step_x * 64 - 12_800 + 8, step_z * 64 - 12_800 + 8);
            if gen.height_at(gx, gz) < SEA_LEVEL && gen.biome_at(gx, gz) == Biome::River {
                chunks.push(ChunkPos::new(gx.div_euclid(CHUNK_SIZE_X as i32), gz.div_euclid(CHUNK_SIZE_Z as i32)));
                if chunks.len() == 48 {
                    break 'sweep;
                }
            }
        }
    }
    assert!(chunks.len() >= 16, "only {} river chunks found", chunks.len());
    let started = Instant::now();
    for &pos in &chunks {
        let gen = &gen;
        std::thread::scope(|scope| {
            scope.spawn(move || std::hint::black_box(gen.generate_chunk(pos)));
        });
    }
    let total = started.elapsed();
    println!(
        "river chunks, cold: {:.2} ms/chunk over {}",
        total.as_secs_f64() * 1000.0 / chunks.len() as f64,
        chunks.len()
    );
}

/// The same chunks, pass by pass.
///
/// `generate_chunk` is seven passes over one array, and a number for
/// the whole says nothing about which of them a change moved. This
/// runs the passes the way `generate_chunk` does, with a clock
/// between each, over the same chunks twice -- the second time with
/// every tile and lake already remembered, which is the steady
/// state a player walking sees.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture which_pass_the_time_goes_to
/// ```
/// **What `ground` costs a chunk**: the passes of
/// `which_pass_the_time_goes_to`, with the ground's work off and on in
/// turn (`GROUND_OFF`), on a fresh generator each round so the column
/// tiles are built every time rather than read back.
///
/// ```text
/// cargo test --release -p primitive_shared --lib -- --ignored --nocapture what_the_ground_costs
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_the_ground_costs_a_chunk() {
    const CHUNKS: i32 = 12;
    let mut totals = [[0f64; 3]; 2];
    for round in 0..6 {
        let off = round % 2 == 0;
        GROUND_OFF.store(off, std::sync::atomic::Ordering::Relaxed);
        let gen = WorldGen::new(1337);
        let mut spent = [0f64; 3];
        for cx in 0..CHUNKS {
            for cz in 0..CHUNKS {
                let (origin_x, origin_z) = (cx * CHUNK_SIZE_X as i32 - 96, cz * CHUNK_SIZE_Z as i32 - 96);
                let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
                let clock = Instant::now();
                let columns = ColumnCache::build(&gen, origin_x, origin_z);
                spent[0] += clock.elapsed().as_secs_f64();
                let clock = Instant::now();
                for lz in 0..CHUNK_SIZE_Z as i32 {
                    for lx in 0..CHUNK_SIZE_X as i32 {
                        gen.fill_column(&mut blocks, lx, lz, origin_x + lx, origin_z + lz, columns.at(lx, lz));
                    }
                }
                gen.place_trees(&mut blocks, origin_x, origin_z, &columns);
                gen.place_boulders(&mut blocks, origin_x, origin_z, &columns);
                spent[1] += clock.elapsed().as_secs_f64();
                let clock = Instant::now();
                gen.place_ground_cover(&mut blocks, origin_x, origin_z, &columns);
                spent[2] += clock.elapsed().as_secs_f64();
                std::hint::black_box(&blocks);
            }
        }
        for (slot, s) in spent.iter().enumerate() {
            totals[usize::from(!off)][slot] += s;
        }
    }
    GROUND_OFF.store(false, std::sync::atomic::Ordering::Relaxed);
    let n = (3 * CHUNKS * CHUNKS) as f64;
    for (name, t) in [("without the ground", totals[0]), ("with the ground", totals[1])] {
        println!(
            "{name}: columns {:.3} | fill+trees+boulders {:.3} | cover {:.3} | total {:.3} ms/chunk",
            t[0] * 1000.0 / n,
            t[1] * 1000.0 / n,
            t[2] * 1000.0 / n,
            t.iter().sum::<f64>() * 1000.0 / n
        );
    }
}

#[test]
#[ignore = "a measurement, not an assertion"]
fn which_pass_the_time_goes_to() {
    let gen = WorldGen::new(1337);
    const CHUNKS: i32 = 12;
    let names = ["columns", "fill", "trees", "deadfall", "boulders", "seabed", "cover", "caves", "cave water"];
    for round in ["cold", "warm"] {
        let mut spent = [0f64; 9];
        for cx in 0..CHUNKS {
            for cz in 0..CHUNKS {
                let origin_x = cx * CHUNK_SIZE_X as i32;
                let origin_z = cz * CHUNK_SIZE_Z as i32;
                let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
                let mut clock = Instant::now();
                let mut lap = |slot: usize, clock: &mut Instant| {
                    spent[slot] += clock.elapsed().as_secs_f64();
                    *clock = Instant::now();
                };
                let columns = ColumnCache::build(&gen, origin_x, origin_z);
                lap(0, &mut clock);
                for lz in 0..CHUNK_SIZE_Z as i32 {
                    for lx in 0..CHUNK_SIZE_X as i32 {
                        let column = columns.at(lx, lz);
                        gen.fill_column(&mut blocks, lx, lz, origin_x + lx, origin_z + lz, column);
                    }
                }
                lap(1, &mut clock);
                gen.place_trees(&mut blocks, origin_x, origin_z, &columns);
                lap(2, &mut clock);
                gen.place_deadfall(&mut blocks, origin_x, origin_z, &columns);
                lap(3, &mut clock);
                gen.place_boulders(&mut blocks, origin_x, origin_z, &columns);
                lap(4, &mut clock);
                gen.place_seabed(&mut blocks, origin_x, origin_z, &columns);
                lap(5, &mut clock);
                gen.place_ground_cover(&mut blocks, origin_x, origin_z, &columns);
                lap(6, &mut clock);
                gen.scatter_in_caves(&mut blocks, origin_x, origin_z);
                lap(7, &mut clock);
                // Timed after the scatter here, which is not where
                // `generate_chunk` runs it -- the cost of the fill is the
                // same either way, and it keeps the slots above comparable
                // with measurements taken before cave water existed.
                gen.flood_caves(&mut blocks, origin_x, origin_z);
                lap(8, &mut clock);
                std::hint::black_box(&blocks);
            }
        }
        let n = (CHUNKS * CHUNKS) as f64;
        let total: f64 = spent.iter().sum();
        let line: Vec<String> = names
            .iter()
            .zip(spent)
            .map(|(name, s)| format!("{name} {:.3}", s * 1000.0 / n))
            .collect();
        println!("{round}: {:.2} ms/chunk = {}", total * 1000.0 / n, line.join(" | "));
    }
}
