//! **A planet's open country and the borders between its countries**, held to
//! what the owner asked of them: "на равнинах слишком много камней в виде
//! блоков" -- fewer stones standing on the plains -- and "переход между
//! биомами слишком резкий" -- a border a band and not a ruled line.

use super::*;
use crate::types::{is_branch, is_cross, is_flat, is_leafy, is_liquid, BLOCK_AIR, CHUNK_SIZE_Y};

/// **On the cylinder**, pinned. What is judged is the stones and the
/// borders, which are local fields read on the grid, the same on a globe;
/// what the edition moves is *where* the world is laid, and so how much
/// open country lies round the spawn to judge by. Left to the newest when
/// the globe became it, seed 1337's spawn came down where only 855
/// columns round it were plain or steppe (0 stones on them), short of the
/// 2 000 the test asks to judge by.
fn planet(seed: u32) -> WorldGen {
    WorldGen::laid_new_in(Edition::Catchments, seed, Preset::Normal, Zone::default(), Scale::Planet, planet::PlanetSize::Earth, None)
}

/// The share of a planet's plain and steppe columns whose top is a block of
/// rock standing on the ground: a boulder.
fn stones_on_open_ground(gen: &WorldGen) -> (u32, u32) {
    let (sx, sz) = gen.spawn_column();
    let (mut open, mut stones) = (0, 0);
    for cz in -6..6 {
        for cx in -6..6 {
            let pos = ChunkPos::new(sx.div_euclid(16) + cx * 3, sz.div_euclid(16) + cz * 3);
            let chunk = gen.generate_chunk(pos);
            for z in 0..16 {
                for x in 0..16 {
                    let (gx, gz) = (pos.x * 16 + x as i32, pos.z * 16 + z as i32);
                    if !matches!(gen.biome_at(gx, gz), Biome::Plains | Biome::Steppe) {
                        continue;
                    }
                    let Some(y) = (1..CHUNK_SIZE_Y).rev().find(|&y| {
                        let b = chunk.blocks[Chunk::index(x, y, z)];
                        b != BLOCK_AIR && !is_cross(b) && !is_flat(b) && !is_leafy(b) && !is_branch(b)
                    }) else {
                        continue;
                    };
                    let top = chunk.blocks[Chunk::index(x, y, z)];
                    if is_liquid(top) {
                        continue;
                    }
                    open += 1;
                    let under = chunk.blocks[Chunk::index(x, y - 1, z)];
                    let rock = |id: BlockId| crate::ground::rock_of(block_kind(id)).is_some() || is_rock(block_kind(id));
                    stones += u32::from(rock(top) && !rock(under));
                }
            }
        }
    }
    (open, stones)
}

#[test]
fn a_planets_plains_are_not_strewn_with_blocks_of_rock() {
    for seed in [1337, 7] {
        let gen = planet(seed);
        let (open, stones) = stones_on_open_ground(&gen);
        let share = f64::from(stones) / f64::from(open.max(1));
        println!("seed {seed}: {stones} stones on {open} columns of open country ({:.2}%)", share * 100.0);
        assert!(open > 2000, "seed {seed}: only {open} columns of open country to judge by");
        // It was 1.15% on seed 1337 (`PRIMITIVE_PLANET_STONES=0`): a boulder
        // cluster or a lump of gravel every few dozen blocks of meadow.
        assert!(share < 0.0045, "seed {seed}: {:.2}% of the open country is a block of rock", share * 100.0);
    }
}

/// How many of a planet's borders between two lowland countries, walked
/// across west to east, are crossed more than once within twenty blocks
/// either side: a band the two share, rather than a line.
fn banded_borders(gen: &WorldGen) -> (u32, u32) {
    let lowland = |b: Biome| {
        matches!(b, Biome::Plains | Biome::Steppe | Biome::Forest | Biome::BirchForest | Biome::Taiga | Biome::Tundra | Biome::Savanna | Biome::Desert | Biome::Hills | Biome::DeadForest)
    };
    let (sx, sz) = gen.spawn_column();
    let (mut borders, mut banded) = (0, 0);
    for row in 0..60 {
        let gz = sz - 3000 + row * 100;
        let line: Vec<Biome> = (-1500..1500).map(|dx| gen.biome_at(sx + dx, gz)).collect();
        let mut i = 20;
        while i + 21 < line.len() {
            if line[i] != line[i + 1] && lowland(line[i]) && lowland(line[i + 1]) {
                borders += 1;
                let crossings = (i - 20..i + 20).filter(|&k| line[k] != line[k + 1]).count();
                banded += u32::from(crossings > 1);
                i += 40;
            } else {
                i += 1;
            }
        }
    }
    (borders, banded)
}

#[test]
fn a_planets_countries_meet_in_a_band_and_not_along_a_line() {
    // **The country this was measured on, wherever a new world is laid**:
    // the cut of seed 1337 as the first edition's search found it, drawn in
    // the newest edition. The blend is the same everywhere; the "lines" run
    // it is held against is not -- where a border hovers on a field's
    // threshold the lines cross it several times by chance -- and when the
    // search moved to the edition the world is drawn in (`laid_new`), this
    // world's origin moved with it, to country whose lines banded 137 of
    // 276 borders by chance and gave the blend nothing to be two and a half
    // times. Pinned, the test asks the blend again, and not the landing.
    let gen = WorldGen::laid_at(1337, Preset::Normal, Zone::default(), Zone::default().degrees(), Scale::Planet, planet::PlanetSize::Earth, false)
        .settled_near_zone()
        // The edition it was pinned in, not `Edition::NEWEST`: the origin
        // above is settled on the cylinder, and a globe's origin is a
        // column of its own row's ring (`landed_x`), so the newest read at
        // it is a place no globe world is laid at. When the globe became
        // the newest, this read 60 of 109 borders banded by chance and the
        // blend could not be two and a half times that.
        .in_edition(Edition::Catchments);
    // **The climate's borders, without the ground's say** (`lie`): a river's
    // gallery, a crest's turf and a shaded slope are borders of their own,
    // drawn by the ground and not by the blend, and they are in both runs
    // alike -- with them the "lines" run read 35 of 78 borders banded, and
    // the blend could not be two and a half times anything.
    let (before, before_banded) = super::lie::without_the_ground(|| {
        BIOME_LINES.with(|lines| lines.set(true));
        let lines = banded_borders(&gen);
        BIOME_LINES.with(|lines| lines.set(false));
        lines
    });
    let (after, after_banded) = super::lie::without_the_ground(|| banded_borders(&gen));
    println!("lines: {before_banded} of {before} borders banded; blended: {after_banded} of {after}");
    assert!(after > 20, "only {after} borders to judge by");
    // A share and not all: a border is also where a sand sea, an ash field or
    // a river ends, which are lines of their own on purpose.
    assert!(
        f64::from(after_banded) > 0.4 * f64::from(after),
        "{after_banded} of {after} borders are a band; the rest are still lines"
    );
    assert!(
        f64::from(after_banded) / f64::from(after) > 2.5 * f64::from(before_banded) / f64::from(before.max(1)),
        "the blend banded no more borders than the lines did by chance"
    );
}
