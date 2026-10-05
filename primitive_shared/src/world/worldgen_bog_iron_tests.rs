use super::tests::{chunk_in, count_of};
use super::*;

/// A few chunks of one country, from whichever seeds have one near
/// the origin.
///
/// Several rather than one, and deliberately: a river chunk found by
/// its centre column may be mostly channel, and a spacing of twenty
/// over the strip of bank that is left is a handful of stones that
/// a single unlucky chunk could hold none of. Three chunks of bank
/// is enough bank that "none at all" means the rule is broken.
fn chunks_of(wanted: Biome) -> Vec<Chunk> {
    let mut found = Vec::new();
    for seed in [1337u32, 42, 7, 2024, 99, 5, 11] {
        if let Some(chunk) = chunk_in(&super::tests::world_for(seed, wanted), wanted) {
            found.push(chunk);
        }
        if found.len() == 3 {
            break;
        }
    }
    assert!(!found.is_empty(), "no {wanted:?} near the origin of seven seeds");
    found
}

fn rusty_stones_in(chunks: &[Chunk]) -> usize {
    chunks.iter().map(|c| count_of(c, BLOCK_RUSTY_STONE)).sum()
}

#[test]
fn rusty_stones_lie_on_riverbanks_and_in_bogs_and_nowhere_else() {
    // The iron a people without a mine has, and it has to be *where
    // the water is* or the walk the recipe charges for is a walk to
    // nowhere: a bank has them, a bog has more, and a meadow -- the
    // biome a player spawns in -- has none, so the first bloom is a
    // reason to leave home.
    assert!(rusty_stones_in(&chunks_of(Biome::River)) > 0, "a riverbank with no bog iron on it");
    assert!(rusty_stones_in(&chunks_of(Biome::Bog)) > 0, "a bog with no bog iron in it");
    // "Nowhere else" cannot be "no meadow chunk has one", because a
    // river runs *through* meadows and its banks are meadow columns
    // -- the first draft of this line said zero and was wrong about
    // every plains chunk with a river in it. What is true is that a
    // meadow chunk with no river within a bank's width of it has
    // none, and that is what is checked: dry country, well away from
    // water, across two seeds.
    let mut dry_chunks = 0;
    for seed in [1337u32, 42] {
        let gen = WorldGen::new(seed);
        for cx in -12..12 {
            for cz in -12..12 {
                let ox = cx * CHUNK_SIZE_X as i32;
                let oz = cz * CHUNK_SIZE_Z as i32;
                let mut wet = false;
                for gz in (oz - BANK_WIDTH)..(oz + CHUNK_SIZE_Z as i32 + BANK_WIDTH) {
                    for gx in (ox - BANK_WIDTH)..(ox + CHUNK_SIZE_X as i32 + BANK_WIDTH) {
                        if matches!(gen.biome_at(gx, gz), Biome::River | Biome::Bog) {
                            wet = true;
                        }
                    }
                }
                if wet || !matches!(gen.biome_at(ox + 8, oz + 8), Biome::Plains | Biome::Forest) {
                    continue;
                }
                let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
                assert_eq!(
                    count_of(&chunk, BLOCK_RUSTY_STONE),
                    0,
                    "rusty stones in a dry chunk at ({cx},{cz}) of seed {seed}: iron without the walk"
                );
                dry_chunks += 1;
                if dry_chunks >= 6 {
                    return;
                }
            }
        }
    }
    assert!(dry_chunks > 0, "no dry meadow anywhere to check");
}

#[test]
fn every_rusty_stone_on_a_bank_is_within_the_bank_of_river_water() {
    // The rule the first draft got wrong, checked against the
    // finished chunk: a stone outside a bog stands within
    // `BANK_WIDTH` of a flooded river column. A stone further from
    // the water than that is a stone a beach or a lakeside could
    // have, and bog iron is what a *river* drops.
    let mut checked = 0;
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        let Some(chunk) = chunk_in(&gen, Biome::River) else { continue };
        let ox = chunk.pos.x * CHUNK_SIZE_X as i32;
        let oz = chunk.pos.z * CHUNK_SIZE_Z as i32;
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                for y in 1..CHUNK_SIZE_Y {
                    if block_kind(chunk.get(lx, y, lz)) != BLOCK_RUSTY_STONE {
                        continue;
                    }
                    let (gx, gz) = (ox + lx as i32, oz + lz as i32);
                    if gen.biome_at(gx, gz) == Biome::Bog {
                        continue;
                    }
                    let river_near = (-BANK_WIDTH..=BANK_WIDTH).any(|dz| {
                        (-BANK_WIDTH..=BANK_WIDTH).any(|dx| {
                            let (nx, nz) = (gx + dx, gz + dz);
                            gen.biome_at(nx, nz) == Biome::River
                                && gen.height_at(nx, nz) < SEA_LEVEL
                        })
                    });
                    assert!(river_near, "a rusty stone at ({gx},{y},{gz}) is not on a bank");
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 0, "no bank stone to check");
}

#[test]
fn a_rusty_stone_never_lies_under_water_or_in_the_air() {
    // Placed by the ground-cover pass, which skips a flooded column
    // and asks the pebble's floor rule -- so every stone stands on a
    // whole dry floor. A stone on the riverbed would be a stone the
    // player has to dive for and cannot see.
    for chunk in chunks_of(Biome::River).iter().chain(chunks_of(Biome::Bog).iter()) {
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                for y in 1..CHUNK_SIZE_Y - 1 {
                    if block_kind(chunk.get(lx, y, lz)) != BLOCK_RUSTY_STONE {
                        continue;
                    }
                    let under = chunk.get(lx, y - 1, lz);
                    assert!(
                        crate::types::can_grow_on(BLOCK_PEBBLE, under),
                        "a rusty stone at ({lx},{y},{lz}) lies on {under}, which no stone lies on"
                    );
                    assert!(
                        !crate::types::is_liquid(chunk.get(lx, y + 1, lz)),
                        "a rusty stone at ({lx},{y},{lz}) is under water"
                    );
                }
            }
        }
    }
}
