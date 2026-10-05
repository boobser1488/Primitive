use super::super::tests::{chunks_in, count_of, world_for};
use super::*;
use crate::types::{
    BLOCK_BLUEBELL, BLOCK_BUTTERCUP, BLOCK_CORNFLOWER, BLOCK_HEATHER, BLOCK_LICHEN, BLOCK_POPPY,
    BLOCK_ROSEHIP_BUSH, BLOCK_THISTLE, BLOCK_YARROW,
};

const SECOND_ROUND: [BlockId; 9] = [
    BLOCK_LICHEN,
    BLOCK_HEATHER,
    BLOCK_ROSEHIP_BUSH,
    BLOCK_BLUEBELL,
    BLOCK_BUTTERCUP,
    BLOCK_CORNFLOWER,
    BLOCK_POPPY,
    BLOCK_YARROW,
    BLOCK_THISTLE,
];

/// Where each plant must be found, and where it must never be.
fn homes(plant: BlockId) -> (&'static [Biome], &'static [Biome]) {
    use Biome::*;
    match plant {
        BLOCK_LICHEN => (&[Tundra], &[Desert, Savanna, Plains, Swamp]),
        BLOCK_HEATHER => (&[Bog], &[Desert, Savanna, Plains, Swamp]),
        BLOCK_ROSEHIP_BUSH => (&[Steppe], &[Desert, Tundra, Bog]),
        BLOCK_BLUEBELL => (&[Forest], &[Desert, Steppe, Plains, Tundra, Savanna]),
        BLOCK_BUTTERCUP => (&[Swamp], &[Desert, Tundra, Savanna]),
        BLOCK_CORNFLOWER => (&[Plains], &[Desert, Tundra, Forest, Bog]),
        BLOCK_POPPY => (&[Steppe], &[Desert, Tundra, Forest, Bog, Swamp]),
        BLOCK_YARROW => (&[Steppe], &[Desert, Tundra, Forest, Bog]),
        BLOCK_THISTLE => (&[Steppe], &[Tundra, Forest, Bog, Swamp]),
        _ => (&[], &[]),
    }
}

/// A handful of chunks of each biome the tests look in, once.
fn sample() -> &'static Vec<(Biome, Vec<crate::types::Chunk>)> {
    static SAMPLE: std::sync::OnceLock<Vec<(Biome, Vec<crate::types::Chunk>)>> = std::sync::OnceLock::new();
    SAMPLE.get_or_init(|| {
        use Biome::*;
        [Tundra, Bog, Steppe, Forest, Swamp, Plains, Desert, Savanna]
            .into_iter()
            .map(|biome| (biome, chunks_in(&world_for(90_2026, biome), biome, 10)))
            .collect()
    })
}

#[test]
fn each_new_plant_grows_in_its_own_country() {
    for plant in SECOND_ROUND {
        let (found_in, _) = homes(plant);
        for biome in found_in {
            let (_, chunks) = sample().iter().find(|(b, _)| b == biome).expect("sampled");
            let count: usize = chunks.iter().map(|c| count_of(c, plant)).sum();
            assert!(
                count > 0,
                "{} chunks of {} and not one {}",
                chunks.len(),
                biome.name(),
                crate::types::block_name(plant)
            );
        }
    }
}

#[test]
fn no_new_plant_grows_where_it_does_not_belong() {
    for plant in SECOND_ROUND {
        let (_, never) = homes(plant);
        for biome in never {
            let Some((_, chunks)) = sample().iter().find(|(b, _)| b == biome) else { continue };
            // Counted only in the chunk's own biome: a sampled chunk's
            // middle is the biome and its edge may be the next country.
            let count: usize = chunks.iter().map(|c| count_of(c, plant)).sum();
            assert!(
                count == 0 || wild_spacing(plant, *biome, false, true).is_some(),
                "{count} {} in {} chunks of {}",
                crate::types::block_name(plant),
                chunks.len(),
                biome.name()
            );
        }
    }
}

#[test]
fn every_new_plant_stands_on_ground_that_holds_it() {
    for (_, chunks) in sample() {
        for chunk in chunks {
            for y in 1..crate::types::CHUNK_SIZE_Y {
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        let here = chunk.get(x, y, z);
                        if SECOND_ROUND.contains(&block_kind(here)) {
                            let under = chunk.get(x, y - 1, z);
                            assert!(
                                crate::types::can_grow_on(here, under),
                                "{} on {}",
                                crate::types::block_name(here),
                                crate::types::block_name(under)
                            );
                        }
                    }
                }
            }
        }
    }
}

/// **Where to stand for a photograph of each country**, in a world made
/// now: the first column of a meadow, a steppe and a wood whose whole
/// chunk and its eight neighbours are that country. A tool, for the
/// before-and-after pictures (`PRIMITIVE_TEST_SPAWN`).
///
/// ```text
/// SEED=1337 cargo test -p primitive_shared --lib where_to_stand -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: prints where each country is"]
fn where_to_stand_for_a_photograph_of_each_country() {
    let seed: u32 = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1337);
    let gen = WorldGen::with_zone(seed, Preset::Normal, super::super::Zone::Temperate);
    for wanted in [Biome::Plains, Biome::Steppe, Biome::Forest, Biome::Savanna] {
        let found = (0..4000).find_map(|step: i32| {
            let (x, z) = ((step % 80 - 40) * 48, (step / 80 - 25) * 48);
            let whole = (-24..=24).step_by(8).all(|dz| (-24..=24).step_by(8).all(|dx| gen.biome_at(x + dx, z + dz) == wanted));
            whole.then_some((x, z))
        });
        println!("{}: {:?}", wanted.name(), found);
    }
}

#[test]
fn a_bluebell_is_a_flower_of_the_shade_and_the_rest_want_the_sky() {
    for plant in SECOND_ROUND {
        for &biome in Biome::ALL {
            let shaded = wild_spacing(plant, biome, true, false).is_some();
            if plant == BLOCK_BLUEBELL {
                assert!(wild_spacing(plant, biome, false, false).is_none(), "a bluebell in the open {}", biome.name());
            } else if plant != BLOCK_LICHEN {
                assert!(!shaded, "{} under a crown in {}", crate::types::block_name(plant), biome.name());
            }
        }
    }
}
