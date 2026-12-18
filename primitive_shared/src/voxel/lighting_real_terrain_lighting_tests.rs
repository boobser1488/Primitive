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

/// The engine's plain, slow flood (`bad_engine_voxel::lighting::plainly`,
/// which says why it exists) over this game's blocks.
fn plainly(blocks: &[BlockId]) -> Vec<u8> {
    bad_engine_voxel::lighting::plainly(blocks, crate::block_table::block_table())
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
