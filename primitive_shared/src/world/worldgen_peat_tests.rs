use super::tests::{chunk_in, chunks_in, count_of, world_for};
use super::*;

/// A chunk with a bog in the middle of it, from whichever of a few
/// seeds has one near the origin.
fn a_bog() -> (WorldGen, Chunk) {
    for seed in [1337u32, 42, 7, 2024, 99] {
        let gen = super::tests::world_for(seed, Biome::Bog);
        if let Some(chunk) = chunk_in(&gen, Biome::Bog) {
            return (gen, chunk);
        }
    }
    panic!("no bog near the origin of five seeds");
}

#[test]
fn a_savanna_shows_bare_sandy_ground_between_its_grass_and_a_forest_does_not() {
    let gen = WorldGen::new(1337);
    // The savanna asked of a world laid where it lives, the forest of the
    // temperate one: at the Earth's scale neither world holds the other's
    // country near enough to search. See `world_for`.
    let savanna = chunks_in(&world_for(1337, Biome::Savanna), Biome::Savanna, 24);
    let sandy: usize = savanna.iter().map(|c| count_of(c, crate::types::BLOCK_SANDY_SOIL)).sum();
    let turf: usize = savanna.iter().map(|c| count_of(c, crate::types::BLOCK_DRY_TURF)).sum();
    let share = sandy as f32 / (sandy + turf).max(1) as f32;
    // Wide bounds on purpose, as the bog's: the claim is "patches of
    // bare ground, and still grassland", not a number -- a savanna
    // that is mostly sand is a desert with trees in it.
    assert!(
        (0.1..0.6).contains(&share),
        "{:.0}% of the savanna floor is bare sandy soil",
        share * 100.0
    );
    // **Per column, not per chunk.** `chunks_in` picks a chunk by the
    // biome at its centre, and a forest chunk with a savanna corner is
    // an ordinary thing: the first run of this test counted that
    // corner's hundred and twenty cells as sandy soil in a forest.
    for chunk in chunks_in(&gen, Biome::Forest, 12) {
        let origin = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
        for y in 0..CHUNK_SIZE_Y {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    if chunk.get(lx, y, lz) != crate::types::BLOCK_SANDY_SOIL {
                        continue;
                    }
                    let here = gen.biome_at(origin.0 + lx as i32, origin.1 + lz as i32);
                    assert_eq!(here, Biome::Savanna, "sandy soil on {} ground", here.name());
                }
            }
        }
    }
}

#[test]
fn a_savanna_has_sticks_lying_in_its_grass() {
    // "в саванне нету палок" -- counted off the real generator, on the
    // columns that really are savanna, lying on the ground and not in
    // a ruin's pile. The bound is loose on purpose: the claim is "a
    // player waking here finds sticks", not the spacing.
    // In a savanna world: see `world_for`.
    let gen = world_for(1337, Biome::Savanna);
    let (mut columns, mut sticks) = (0usize, 0usize);
    for chunk in chunks_in(&gen, Biome::Savanna, 24) {
        let origin = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                if gen.biome_at(origin.0 + lx as i32, origin.1 + lz as i32) != Biome::Savanna {
                    continue;
                }
                columns += 1;
                for y in 1..CHUNK_SIZE_Y {
                    if chunk.get(lx, y, lz) == BLOCK_STICK
                        && crate::types::can_grow_on(BLOCK_STICK, chunk.get(lx, y - 1, lz))
                    {
                        sticks += 1;
                    }
                }
            }
        }
    }
    assert!(columns > 2_000, "only {columns} columns of savanna to count in");
    assert!(
        sticks * 80 >= columns,
        "{sticks} sticks on {columns} columns of savanna: one in {}",
        columns / sticks.max(1)
    );
}

#[test]
fn dry_grass_grows_on_the_savannas_dry_ground_and_nowhere_else() {
    // In a savanna world: see `world_for`.
    let gen = world_for(1337, Biome::Savanna);
    let mut tufts = 0;
    for chunk in chunks_in(&gen, Biome::Savanna, 24) {
        for y in 1..CHUNK_SIZE_Y {
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    if crate::types::block_kind(chunk.get(lx, y, lz)) != crate::types::BLOCK_DRY_GRASS {
                        continue;
                    }
                    // Both of the savanna's dry grounds: the bare sandy
                    // soil and the dry turf round it.
                    // ...whole or cut to a lip up a slope, which holds a
                    // tuft as the whole block does (`types::can_grow_on`).
                    let under = crate::dig::whole(chunk.get(lx, y - 1, lz));
                    assert!(
                        under == crate::types::BLOCK_SANDY_SOIL || under == crate::types::BLOCK_DRY_TURF,
                        "dry grass at ({lx},{y},{lz}) on block {under}, not on dry ground"
                    );
                    tufts += 1;
                }
            }
        }
    }
    assert!(tufts > 0, "twenty-four chunks of savanna and no dry grass on its bare ground");
    assert!(crate::types::can_grow_on(crate::types::BLOCK_DRY_GRASS, crate::types::BLOCK_SANDY_SOIL));
    assert!(!crate::types::can_grow_on(crate::types::BLOCK_DRY_GRASS, BLOCK_GRASS));
    assert!(!crate::types::can_grow_on(BLOCK_TALL_GRASS, crate::types::BLOCK_SANDY_SOIL));
}

#[test]
fn a_bog_has_peat_under_its_turf_and_a_meadow_has_none() {
    // The soil of a bog is peat, which is what makes a bog worth a
    // shovel (see `types::BLOCK_PEAT`); the soil of a meadow is
    // dirt, which is what keeps the fuel somewhere you have to go.
    let (gen, bog) = a_bog();
    assert!(count_of(&bog, BLOCK_PEAT) > 0, "a bog with no peat in it");
    let plains = chunk_in(&gen, Biome::Plains)
        .or_else(|| chunk_in(&WorldGen::new(1337), Biome::Plains))
        .expect("no plains anywhere");
    assert_eq!(count_of(&plains, BLOCK_PEAT), 0, "peat under a meadow");
}

#[test]
fn the_peat_of_a_bog_is_two_to_four_layers_and_reaches_the_surface_where_it_is_wet() {
    // Two to four layers of it under the turf, not the soil depth
    // the slope would have given. And where the bog is wet the
    // turf is gone and the peat runs to the top -- a third to a
    // fifth cell -- which is the brown that tells a bog from a
    // marsh at a glance and the place a player digs it without
    // lifting turf first.
    let (gen, bog) = a_bog();
    let origin_x = bog.pos.x * CHUNK_SIZE_X as i32;
    let origin_z = bog.pos.z * CHUNK_SIZE_Z as i32;
    let (mut columns, mut bare) = (0, 0);
    for lz in 0..CHUNK_SIZE_Z {
        for lx in 0..CHUNK_SIZE_X {
            let (gx, gz) = (origin_x + lx as i32, origin_z + lz as i32);
            if gen.biome_at(gx, gz) != Biome::Bog {
                continue;
            }
            let height = gen.height_at(gx, gz);
            if height < gen.water_level_at(gx, gz) {
                continue;
            }
            let top = block_kind(bog.get(lx, height as usize, lz));
            if !matches!(top, BLOCK_GRASS | BLOCK_PEAT) {
                // Clay, gravel, a cave mouth: not the bog's own
                // surface, and not this test's business.
                continue;
            }
            let mut run = 0;
            let mut y = if top == BLOCK_PEAT { height } else { height - 1 };
            while y > BEDROCK_TOP && block_kind(bog.get(lx, y as usize, lz)) == BLOCK_PEAT {
                run += 1;
                y -= 1;
            }
            if block_kind(bog.get(lx, y as usize, lz)) == BLOCK_AIR {
                continue; // a cave took the rest
            }
            columns += 1;
            bare += (top == BLOCK_PEAT) as i32;
            let expected = if top == BLOCK_PEAT { 3..=5 } else { 2..=4 };
            assert!(
                expected.contains(&run),
                "{run} layers of peat under a top of {} at {gx},{gz}",
                crate::types::block_name(top)
            );
        }
    }
    assert!(columns > 20, "only {columns} bog columns to look at");
    assert!(bare > 0, "no bare peat anywhere in a bog chunk");
    assert!(bare < columns, "the whole bog is bare peat -- the turf is gone everywhere");
}
