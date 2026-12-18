//! **"Равнины это просто менее пышные леса… лес везде"**: what a large
//! stretch of every kind of world is made of, held to the promise that it
//! is several kinds of country and not one wood at several densities.
//!
//! **A planet's**, every size of it. The planes -- the endless one included
//! -- are printed beside them for comparison and held to nothing new here:
//! a plane is a world somebody may have explored already, and its new chunks
//! grow and stand exactly as its old ones did
//! (`an_old_worlds_new_chunks_are_the_old_generators_to_the_block`).

use super::*;

/// The endless plane and each size of planet, one seed.
fn worlds(seed: u32) -> Vec<(String, WorldGen)> {
    let mut out = vec![(
        "plane".to_string(),
        WorldGen::with_scale(seed, Preset::Normal, Zone::default(), Scale::Landforms),
    )];
    for &size in planet::PlanetSize::ALL {
        out.push((
            format!("{size:?}"),
            // On the cylinder, pinned: a census of the country round one
            // seed's home, and the globe lays home elsewhere. Left to the
            // newest when the globe became it, seed 1337's three homes were
            // mountain and desert country with no steppe sampled at all
            // (0 of 4 620) -- whether a globe has less steppe overall is
            // not measured by a census of three homes, and is open
            // (`docs/world/sphere_plan.md`, step 6).
            WorldGen::laid_new_in(Edition::Catchments, seed, Preset::Normal, Zone::default(), Scale::Planet, size, None),
        ));
    }
    out
}

/// How a column's country reads from a hilltop: a wood, open ground with a
/// tree here and there, or open ground with none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
enum Cover {
    Wood,
    Parkland,
    Open,
}

/// The trees rooted in the twelve-by-twelve round a column, by the column's
/// own biome: what an eye standing there counts.
fn cover(gen: &WorldGen, gx: i32, gz: i32, biome: Biome) -> Cover {
    let mut trees = 0;
    for dz in 0..12 {
        for dx in 0..12 {
            trees += gen.tree_at(gx + dx, gz + dz, biome) as u32;
        }
    }
    match trees {
        0 => Cover::Open,
        1..=3 => Cover::Parkland,
        _ => Cover::Wood,
    }
}

/// How many blocks a table raises a world column: its height, less its
/// height with the places off (`PLACES_OFF`, which takes the tables away with
/// the tors and the combes -- a tor is a few blocks, a table a dozen and more).
fn raised(gen: &WorldGen, gx: i32, gz: i32) -> i32 {
    let on = gen.height_at(gx, gz);
    super::PLACES_OFF.with(|off| off.set(true));
    let off = gen.height_at(gx, gz);
    super::PLACES_OFF.with(|off| off.set(false));
    on - off
}

/// What a stretch of a world is made of: the share of its land in each
/// biome, in each cover, and on a plateau.
struct Census {
    land: u32,
    biomes: std::collections::HashMap<Biome, u32>,
    covers: std::collections::HashMap<Cover, u32>,
    plateau: u32,
}

impl Census {
    fn of(gen: &WorldGen, reach: i32, step: usize) -> Census {
        let mut census = Census { land: 0, biomes: Default::default(), covers: Default::default(), plateau: 0 };
        for gz in (-reach..reach).step_by(step) {
            for gx in (-reach..reach).step_by(step) {
                let biome = gen.biome_at(gx, gz);
                if matches!(biome, Biome::Ocean | Biome::Beach | Biome::River | Biome::IceSheet) {
                    continue;
                }
                census.land += 1;
                *census.biomes.entry(biome).or_default() += 1;
                *census.covers.entry(cover(gen, gx, gz, biome)).or_default() += 1;
                census.plateau += (raised(gen, gx, gz) >= 8) as u32;
            }
        }
        census
    }

    fn share_of(&self, n: u32) -> f32 {
        n as f32 / self.land.max(1) as f32
    }

    fn cover(&self, cover: Cover) -> f32 {
        self.share_of(self.covers.get(&cover).copied().unwrap_or(0))
    }

    fn line(&self) -> String {
        let mut shares: Vec<(Biome, u32)> = self.biomes.iter().map(|(&b, &n)| (b, n)).collect();
        shares.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let biomes: Vec<String> =
            shares.iter().map(|&(b, n)| format!("{} {:.0}%", b.name(), self.share_of(n) * 100.0)).collect();
        format!(
            "land {} | wood {:.0}% parkland {:.0}% open {:.0}% plateau {:.1}% | {}",
            self.land,
            self.cover(Cover::Wood) * 100.0,
            self.cover(Cover::Parkland) * 100.0,
            self.cover(Cover::Open) * 100.0,
            self.share_of(self.plateau) * 100.0,
            biomes.join(", ")
        )
    }
}

/// Prints the census of every kind of world, for looking at.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture what_the_country_is_made_of
/// ```
#[test]
#[ignore = "diagnostic: prints what every kind of world's land is made of"]
fn what_the_country_is_made_of() {
    for seed in [1337, 7, 99_999] {
        for (name, gen) in worlds(seed) {
            println!("seed {seed} {name}: {}", Census::of(&gen, 6_000, 120).line());
        }
    }
}

#[test]
fn a_large_stretch_of_country_is_mostly_open_and_has_open_meadow_parkland_steppe_and_plateau_in_it() {
    // Three sizes of planet, one seed, nine and a half kilometres square
    // each: the worlds a player makes now, measured the way
    // `what_the_country_is_made_of` prints them, coarser. Not the planes:
    // every plane is a world somebody may have explored already, and its new
    // chunks grow what its old ones grew.
    let mut open_meadow = 0;
    let mut parkland = 0;
    let mut steppe = 0;
    let mut plateau = 0;
    let mut land = 0;
    for (name, gen) in worlds(1337).into_iter().skip(1).take(3) {
        let census = Census::of(&gen, 4_800, 160);
        println!("{name}: {}", census.line());
        assert!(
            census.cover(Cover::Wood) < 0.35,
            "{name}: {:.0}% of the land is wood -- the woods are the country, not a place in it",
            census.cover(Cover::Wood) * 100.0
        );
        assert!(
            census.cover(Cover::Open) > 0.40,
            "{name}: only {:.0}% of the land has no tree in sight",
            census.cover(Cover::Open) * 100.0
        );
        land += census.land;
        steppe += census.biomes.get(&Biome::Steppe).copied().unwrap_or(0);
        plateau += census.plateau;
        let step = 160;
        for gz in (-4_800..4_800).step_by(step) {
            for gx in (-4_800..4_800).step_by(step) {
                if gen.biome_at(gx, gz) == Biome::Plains {
                    match cover(&gen, gx, gz, Biome::Plains) {
                        Cover::Open => open_meadow += 1,
                        Cover::Parkland => parkland += 1,
                        Cover::Wood => {}
                    }
                }
            }
        }
    }
    assert!(open_meadow > 20, "only {open_meadow} samples of meadow with no tree in it");
    assert!(parkland > 20, "only {parkland} samples of meadow with lone trees standing in it");
    assert!(steppe as f32 > 0.03 * land as f32, "steppe is {steppe} samples of {land}");
    assert!(plateau as f32 > 0.01 * land as f32, "plateau is {plateau} samples of {land}");
}

#[test]
fn a_plateau_is_a_flat_table_with_a_steep_rim() {
    // On the cylinder, as `worlds`: the globe's Medium home of seed 1337
    // is mountain country with 2 tables in the twelve kilometres read.
    let gen = WorldGen::laid_new_in(Edition::Catchments, 1337, Preset::Normal, Zone::default(), Scale::Planet, planet::PlanetSize::Medium, None);
    let mut tables = 0;
    let mut steep = 0;
    'search: for gz in (-6_000..6_000).step_by(96) {
        for gx in (-6_000..6_000).step_by(96) {
            // On a table and not on its rim: raised its full height here and
            // six blocks every way.
            let lift = raised(&gen, gx, gz);
            if lift < 10 || [(6, 0), (-6, 0), (0, 6), (0, -6)].iter().any(|&(dx, dz)| raised(&gen, gx + dx, gz + dz) < lift - 2) {
                continue;
            }
            // **Flat on top**: of the ground twelve blocks round, nine samples
            // a side three blocks apart, nine steps in ten between neighbours
            // are a block or none -- no hill, no knoll, no grain. A top may lean with the broad
            // country under it, and where a planet's coast or hills only half
            // allow a table it does (`landforms::plateau`), at most a block in
            // three; and a river's channel may cut through it as a canyon.
            let grid: Vec<Vec<i32>> = (-4..=4)
                .map(|dz| (-4..=4).map(|dx| gen.height_at(gx + dx * 3, gz + dz * 3)).collect())
                .collect();
            let mut steps = Vec::new();
            for row in 0..9 {
                for col in 0..9 {
                    if col < 8 {
                        steps.push((grid[row][col + 1] - grid[row][col]).abs());
                    }
                    if row < 8 {
                        steps.push((grid[row + 1][col] - grid[row][col]).abs());
                    }
                }
            }
            let smooth = steps.iter().filter(|&&d| d <= 1).count();
            assert!(
                smooth * 10 >= steps.len() * 9,
                "the table at {gx}, {gz} is not flat: {} of {} steps on its top more than a block: {grid:?}",
                steps.len() - smooth,
                steps.len()
            );
            tables += 1;
            // **A steep rim**: walking off the table, from the brow -- the last
            // column still raised all but two blocks of its height -- to the
            // foot, where it is raised two or less, inside sixteen blocks, in
            // at least one of four directions (the rim is twelve blocks of
            // distance across it, `landforms::PLATEAU_RIM`, and a walk along
            // an axis crosses it at a slant).
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let lifted = |d: i32| raised(&gen, gx + dx * d, gz + dz * d);
                let Some(foot) = (1..800).find(|&d| lifted(d) <= 2) else { continue };
                let brow = (0..foot).rev().find(|&d| lifted(d) >= lift - 2).unwrap_or(0);
                if foot - brow <= 16 {
                    steep += 1;
                    break;
                }
            }
            if tables >= 10 {
                break 'search;
            }
        }
    }
    println!("{tables} tables, {steep} with a steep rim");
    assert!(tables >= 3, "only {tables} tables in twelve kilometres of country");
    assert!(steep * 4 >= tables * 3, "{steep} of {tables} tables have a steep rim anywhere round them");
}
