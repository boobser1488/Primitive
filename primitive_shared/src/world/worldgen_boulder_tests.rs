use super::tests::sample_chunks;
use super::*;

/// Whether a column, by the height field alone, is ground a boulder
/// may lie on: the rule of `boulder_ground` re-derived from
/// `height_at` so the test does not trust the cache it is checking.
fn justified(gen: &WorldGen, gx: i32, gz: i32) -> bool {
    let height = gen.height_at(gx, gz);
    if height <= SEA_LEVEL + 2 || height < gen.water_level_at(gx, gz) {
        return false;
    }
    gen.slope_at(gx, gz, height) >= BANK_SLOPE
        || [(2, 0), (-2, 0), (0, 2), (0, -2)]
            .iter()
            .any(|&(dx, dz)| gen.height_at(gx + dx, gz + dz) - height >= CLIFF_STEP)
}

#[test]
fn a_boulder_lies_on_a_bank_or_under_a_cliff_and_never_in_a_meadow() {
    // The first question a player asks about a rock in a field is
    // how it got there, and the generator has to have an answer:
    // it rolled, or it fell. Every solid rock block sitting on the
    // surface has to be within one column of ground that says which.
    let seed = 1337;
    let gen = WorldGen::new(seed);
    let mut boulders = 0;
    for chunk in sample_chunks(seed, 6) {
        let origin_x = chunk.pos.x * CHUNK_SIZE_X as i32;
        let origin_z = chunk.pos.z * CHUNK_SIZE_Z as i32;
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let (gx, gz) = (origin_x + lx as i32, origin_z + lz as i32);
                let height = gen.height_at(gx, gz);
                let above = height + 1;
                if above >= CHUNK_SIZE_Y as i32 {
                    continue;
                }
                // The sea floor's boulders answer to a rule of their own
                // -- deep enough not to be a step out of the surf -- and
                // their own test beside `sea_boulder`. This one is about
                // what a slope sheds onto dry ground.
                if height < SEA_LEVEL - 1 && gen.biome_from(gx, gz, height) == Biome::Ocean {
                    continue;
                }
                // ...and so do the stones standing in a river's rapids,
                // which the water broke loose rather than a slope: see
                // `banks::place_rapid_stones`.
                if height < SEA_LEVEL && gen.biome_from(gx, gz, height) == Biome::River {
                    continue;
                }
                if !matches!(
                    block_kind(chunk.get(lx, above as usize, lz)),
                    BLOCK_COBBLESTONE | BLOCK_GRANITE
                ) {
                    continue;
                }
                boulders += 1;
                let mut explained = false;
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        explained |= justified(&gen, gx + dx, gz + dz);
                    }
                }
                assert!(explained, "a boulder at {gx},{above},{gz} with nothing to explain it");
            }
        }
    }
    assert!(boulders > 20, "only {boulders} boulders in 169 chunks");
}

#[test]
fn granite_country_sheds_granite_and_the_lowlands_shed_cobble() {
    // A boulder is the rock it came off. Both kinds have to exist,
    // and a granite boulder has to be somewhere granite is the rock.
    let mut granite = 0;
    let mut cobble = 0;
    for seed in [1337u32, 42] {
        let gen = WorldGen::new(seed);
        for chunk in sample_chunks(seed, 7) {
            let origin_x = chunk.pos.x * CHUNK_SIZE_X as i32;
            let origin_z = chunk.pos.z * CHUNK_SIZE_Z as i32;
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let (gx, gz) = (origin_x + lx as i32, origin_z + lz as i32);
                    let above = gen.height_at(gx, gz) + 1;
                    if above >= CHUNK_SIZE_Y as i32 {
                        continue;
                    }
                    match block_kind(chunk.get(lx, above as usize, lz)) {
                        BLOCK_GRANITE => {
                            granite += 1;
                            let biome = gen.biome_at(gx, gz);
                            let high = gen.height_at(gx, gz) >= SEA_LEVEL + 20;
                            assert!(
                                matches!(biome, Biome::Mountains | Biome::SnowyPeaks) || high,
                                "a granite boulder in a {} at {gx},{gz}",
                                biome.name()
                            );
                        }
                        BLOCK_COBBLESTONE => cobble += 1,
                        _ => {}
                    }
                }
            }
        }
    }
    assert!(cobble > 0, "no cobble boulders anywhere");
    assert!(granite > 0, "no granite boulders anywhere");
}

#[test]
fn scree_lies_under_a_face_and_never_in_the_open() {
    // Rubble on dry ground away from water has to be scree, and scree
    // has to have a face over it. (Scree was gravel until the gravel
    // came off the mountains; see the surface pass.)
    // The other direction too: some of it exists, or the rule is
    // dead code that reads as a feature.
    let seed = 1337;
    let gen = WorldGen::new(seed);
    let mut scree = 0;
    for chunk in sample_chunks(seed, 6) {
        let origin_x = chunk.pos.x * CHUNK_SIZE_X as i32;
        let origin_z = chunk.pos.z * CHUNK_SIZE_Z as i32;
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let (gx, gz) = (origin_x + lx as i32, origin_z + lz as i32);
                let height = gen.height_at(gx, gz);
                let top = block_kind(chunk.get(lx, height as usize, lz));
                // ...and gravel is the water's alone: none on a dry
                // hillside, which is where the player found it.
                if top == BLOCK_GRAVEL && height > gen.water_level_at(gx, gz) + 2 {
                    let wet = (-1..=1).any(|dz| {
                        (-1..=1).any(|dx| gen.height_at(gx + dx, gz + dz) <= gen.water_level_at(gx + dx, gz + dz) + 2)
                    });
                    assert!(wet, "gravel on dry ground at {gx},{height},{gz}");
                }
                // Scree is laid top and filler both; a single cobble at
                // the surface is something else's (a ruin's floor).
                if top != BLOCK_COBBLESTONE || block_kind(chunk.get(lx, height as usize - 1, lz)) != BLOCK_COBBLESTONE {
                    continue;
                }
                // Not a river bed, not near any water, and not a
                // gravel deposit -- the deposit field puts gravel on
                // a bank below `GRAVEL_DEPOSIT` wherever the bank
                // is: what is left is scree.
                let beside_water = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
                    gen.height_at(gx + dx, gz + dz) < gen.water_level_at(gx + dx, gz + dz)
                });
                if height <= SEA_LEVEL + 2
                    || height < gen.water_level_at(gx, gz)
                    || beside_water
                {
                    continue;
                }
                scree += 1;
                let under_a_face = [(2, 0), (-2, 0), (0, 2), (0, -2)]
                    .iter()
                    .any(|&(dx, dz)| gen.height_at(gx + dx, gz + dz) - height >= CLIFF_STEP);
                assert!(under_a_face, "scree at {gx},{height},{gz} with no face over it");
            }
        }
    }
    assert!(scree > 10, "only {scree} columns of scree in 169 chunks");
}
