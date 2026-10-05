use super::*;

/// Checksums the isolated light of real generated chunks.
///
/// Run before and after a change to `compute_isolated`: the numbers
/// must match. A change that only *mostly* seeds the flood produces
/// darker chunks that the cross-chunk pass then has to repair on the
/// main thread, which is a stutter rather than a visible fault.
#[test]
#[ignore = "diagnostic: prints a checksum"]
fn checksum_real_terrain_lighting() {
    use crate::worldgen::WorldGen;
    let gen = WorldGen::new(4242);
    let mut total: u64 = 0xcbf29ce484222325;
    let mut lit = 0u64;
    for cx in -3..=3 {
        for cz in -3..=3 {
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            let data = compute_isolated(&chunk.blocks);
            for b in &data {
                total ^= *b as u64;
                total = total.wrapping_mul(0x100000001b3);
                lit += (*b & 0x0F) as u64;
            }
        }
    }
    println!("isolated light checksum {total:016x} sum {lit}");
}

/// `compute_isolated` written the plain way: a column at a time, and
/// every lit cell queued rather than only the ones with a darker
/// neighbour.
///
/// Slow and obviously right, which is the entire job. The real one
/// sweeps planes instead of columns and decides what to seed from the
/// light array alone -- two arguments about *order* and *what can be
/// skipped*, neither of which is visible in the answer. This is what
/// makes "neither of which is visible" a thing the test suite checks
/// rather than a thing the comments claim.
fn plainly(blocks: &[BlockId]) -> Vec<u8> {
    let mut data = vec![0u8; CHUNK_VOLUME];
    let mut sky = VecDeque::new();
    let mut block = VecDeque::new();

    for lz in 0..CHUNK_SIZE_Z {
        for lx in 0..CHUNK_SIZE_X {
            let mut level = MAX_LIGHT;
            for y in (0..CHUNK_SIZE_Y).rev() {
                let idx = Chunk::index(lx, y, lz);
                let here = sky_below(level, blocks[idx]);
                data[idx] = (data[idx] & 0xF0) | here;
                level = sky_onward(here, blocks[idx]);
                if level == 0 {
                    break;
                }
            }
        }
    }
    for (idx, cell) in data.iter().enumerate() {
        if cell & 0x0F > 1 {
            sky.push_back(idx);
        }
    }
    for (idx, &id) in blocks.iter().enumerate() {
        let emission = light_emission(id);
        if emission > 0 {
            data[idx] = (data[idx] & 0x0F) | (emission << 4);
            block.push_back(idx);
        }
    }
    flood_local(blocks, &mut data, sky, Channel::Sky);
    flood_local(blocks, &mut data, block, Channel::Block);
    data
}

#[test]
fn sweeping_planes_and_seeding_sparsely_light_a_chunk_the_same_as_the_plain_way() {
    use crate::worldgen::WorldGen;
    let gen = WorldGen::new(4242);
    // Several chunks rather than one: the two versions can only
    // disagree where a skyline is ragged or a cave reaches the
    // surface, and a single chunk is not guaranteed to have either.
    for (cx, cz) in [(0, 0), (5, 5), (-3, 7), (11, -2), (-8, -8)] {
        let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
        assert_eq!(
            compute_isolated(&chunk.blocks),
            plainly(&chunk.blocks),
            "chunk ({cx}, {cz})"
        );
    }
}
