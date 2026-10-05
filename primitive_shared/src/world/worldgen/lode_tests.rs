//! A planet's lodes and the signs over them (`lode`): every lode in a rock
//! that holds its ore, and every gossan and every piece of float a short dig
//! above a lode -- or, for the river's float, on a bank.

use super::*;
use crate::lode::{fits, host, Host, SIGN_REACH};
use crate::types::{block_kind, BLOCK_GOSSAN, BLOCK_MALACHITE, BLOCK_STREAM_TIN};

/// The hill chunks of a small planet, away from the spawn (whose hill is
/// kept clear of copper, `COPPER_CLEAR`), generated: the country lodes
/// come near the top of the rock in.
fn hill_chunks(seed: u32, want: usize) -> (WorldGen, Vec<Chunk>) {
    let gen = WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small);
    let mut chunks = Vec::new();
    'search: for cx in (40..200).step_by(5) {
        for cz in (-80..80).step_by(5) {
            let ground = gen.height_at(cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
            if WorldGen::copper_country(ground) < 0.3 {
                continue;
            }
            chunks.push(gen.generate_chunk(ChunkPos::new(cx, cz)));
            if chunks.len() >= want {
                break 'search;
            }
        }
    }
    (gen, chunks)
}

fn cells(chunk: &Chunk) -> impl Iterator<Item = (usize, usize, usize, BlockId)> + '_ {
    (1..CHUNK_SIZE_Y).flat_map(move |y| {
        (0..CHUNK_SIZE_Z).flat_map(move |z| (0..CHUNK_SIZE_X).map(move |x| (x, y, z, chunk.get(x, y, z))))
    })
}

/// A metal lode within `reach` cells under (x, y, z).
fn lode_below(chunk: &Chunk, x: usize, y: usize, z: usize, reach: usize) -> bool {
    (1..=reach.min(y - 1)).any(|down| crate::lode::shows_at_surface(chunk.get(x, y - down, z)))
}

#[test]
fn on_a_planet_every_lode_lies_in_a_rock_that_holds_its_ore() {
    let (_, chunks) = hill_chunks(4242, 12);
    assert!(!chunks.is_empty(), "no hill country on the planet to look in");
    let mut lodes = 0;
    let mut in_named_rock = 0;
    for chunk in &chunks {
        for (x, y, z, id) in cells(chunk) {
            if !crate::lode::is_ore(id) {
                continue;
            }
            assert!(
                fits(id, host(id)),
                "{} at {x},{y},{z} of {:?} lies in {:?}, which does not hold it",
                crate::types::block_name(id),
                chunk.pos,
                host(id)
            );
            lodes += 1;
            in_named_rock += usize::from(host(id) != Host::Stone);
        }
    }
    println!("{} hill chunks: {lodes} lode cells, {in_named_rock} of them in a named rock", chunks.len());
    assert!(lodes > 0, "{} hill chunks and not one lode", chunks.len());
    assert!(in_named_rock > 0, "{lodes} lodes and every one of them in plain stone: the hosts are never drawn");
}

#[test]
fn every_gossan_and_every_float_on_a_planet_has_a_lode_a_short_dig_under_it() {
    let (gen, chunks) = hill_chunks(4242, 12);
    let reach = 2 * SIGN_REACH as usize;
    let (mut gossans, mut floats) = (0, 0);
    for chunk in &chunks {
        let ox = chunk.pos.x * CHUNK_SIZE_X as i32;
        let oz = chunk.pos.z * CHUNK_SIZE_Z as i32;
        for (x, y, z, id) in cells(chunk) {
            match block_kind(id) {
                BLOCK_GOSSAN => {
                    assert!(lode_below(chunk, x, y, z, reach), "a gossan at {x},{y},{z} of {:?} over no lode", chunk.pos);
                    gossans += 1;
                }
                BLOCK_MALACHITE | BLOCK_STREAM_TIN => {
                    if lode_below(chunk, x, y, z, reach) {
                        floats += 1;
                        continue;
                    }
                    // ...or the river's: on a bank, within reach of its water.
                    let (gx, gz) = (ox + x as i32, oz + z as i32);
                    let bank = (-BANK_WIDTH..=BANK_WIDTH)
                        .any(|dz| (-BANK_WIDTH..=BANK_WIDTH).any(|dx| gen.biome_at(gx + dx, gz + dz) == Biome::River));
                    assert!(bank, "a {} at {gx},{y},{gz} over no lode and on no bank", crate::types::block_name(id));
                }
                _ => {}
            }
        }
    }
    println!("{} hill chunks: {gossans} gossan cells, {floats} pieces of float over a lode", chunks.len());
    assert!(gossans + floats > 0, "{} hill chunks and not one sign of a lode on them", chunks.len());
}

#[test]
fn an_older_world_has_no_gossan_no_malachite_and_only_plain_lodes() {
    let gen = WorldGen::with_scale(4242, Preset::Normal, Zone::Temperate, Scale::Landforms);
    for (cx, cz) in [(0, 0), (60, -20), (120, 40)] {
        let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
        for (x, y, z, id) in cells(&chunk) {
            assert!(!matches!(block_kind(id), BLOCK_GOSSAN | BLOCK_MALACHITE), "a planet's sign at {x},{y},{z} of an older world");
            if crate::lode::is_ore(id) {
                assert_eq!(id, block_kind(id), "a lode in an older world carries a host");
            }
        }
    }
}
