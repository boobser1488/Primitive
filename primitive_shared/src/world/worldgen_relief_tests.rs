use super::*;

/// Every column of a wide sweep, with its slope.
/// **The sweep has to be several continents across, or it is a
/// sample of one hillside.**
///
/// It was 1800 blocks square, which was three continent lobes while
/// a lobe was six hundred blocks and *less than one* once they were
/// widened. The abyss check then came back with almost no deep water
/// and reported a broken ocean about a world that had simply got
/// bigger than the ruler. Widened with the world, and the strides
/// widened with it so the number of samples stayed about the same.
fn sweep(gen: &WorldGen) -> Vec<(i32, i32, i32, f32)> {
    let mut out = Vec::new();
    for gx in (-3200..3200).step_by(11) {
        for gz in (-3200..3200).step_by(23) {
            let height = gen.height_at(gx, gz);
            out.push((gx, gz, height, gen.slope_at(gx, gz, height)));
        }
    }
    out
}

/// What the height field actually produces, as percentiles.
///
/// Every threshold in `surface_for` is a number against this
/// distribution, and guessing at them is how a rule meant for
/// cliffs ends up firing on nothing or on everything -- the first
/// pass at the slope rules matched thirteen columns in eighty
/// thousand.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture terrain_numbers
/// ```
/// How much of the land is flat, how much is cliff and how much stands
/// above the mountain line, over four seeds -- the numbers "fewer
/// mountains, more plain" is measured in. Flat and cliff are the cliff
/// test's own lines (`slope < 0.5`, `ROCK_SLOPE`), so the two cannot
/// drift apart.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture how_much_of_the_land_is_flat
/// ```
#[test]
#[ignore = "diagnostic: prints the share of flat, cliff and mountain land"]
fn how_much_of_the_land_is_flat() {
    for seed in [1u32, 7, 1234, 99999] {
        let gen = WorldGen::new(seed);
        let (mut land, mut flat, mut cliff, mut mountain) = (0u32, 0u32, 0u32, 0u32);
        let mut above = 0i64;
        for gx in (-3000..3000).step_by(23) {
            for gz in (-3000..3000).step_by(29) {
                let h = gen.height_at(gx, gz);
                if h < SEA_LEVEL {
                    continue;
                }
                land += 1;
                above += (h - SEA_LEVEL) as i64;
                let slope = gen.slope_at(gx, gz, h);
                flat += (slope < 0.5) as u32;
                cliff += (slope >= ROCK_SLOPE) as u32;
                mountain += (h > SEA_LEVEL + 42) as u32;
            }
        }
        let pct = |n: u32| n * 100 / land.max(1);
        println!(
            "seed {seed}: of the land, flat {}%, cliff {}%, above the mountain line {}%, \
             mean height over the sea {:.1}",
            pct(flat),
            pct(cliff),
            pct(mountain),
            above as f64 / land.max(1) as f64
        );
    }
}

#[test]
#[ignore = "diagnostic: prints terrain percentiles"]
fn terrain_numbers() {
    let gen = WorldGen::new(1234);
    let mut continents: Vec<f64> = Vec::new();
    let mut slopes: Vec<f32> = Vec::new();
    let mut depths: Vec<i32> = Vec::new();
    for gx in (-900..900).step_by(5) {
        for gz in (-900..900).step_by(11) {
            let h = gen.height_at(gx, gz);
            continents.push(gen.continent(gx, gz));
            if h >= SEA_LEVEL {
                slopes.push(gen.slope_at(gx, gz, h));
            } else {
                depths.push(SEA_LEVEL - h);
            }
        }
    }
    continents.sort_by(|a, b| a.partial_cmp(b).unwrap());
    slopes.sort_by(|a, b| a.partial_cmp(b).unwrap());
    depths.sort();
    let c = |p: usize| continents[continents.len() * p / 100];
    let s = |p: usize| slopes[slopes.len() * p / 100];
    let d = |p: usize| depths[depths.len() * p / 100];
    println!("continent p1 {:.2} p5 {:.2} p20 {:.2} p50 {:.2} p95 {:.2}", c(1), c(5), c(20), c(50), c(95));
    println!("slope p50 {:.2} p80 {:.2} p90 {:.2} p95 {:.2} p99 {:.2} max {:.2}",
        s(50), s(80), s(90), s(95), s(99), slopes[slopes.len() - 1]);
    println!("depth p10 {} p50 {} p90 {} max {} | wet {} dry {}",
        d(10), d(50), d(90), depths[depths.len() - 1], depths.len(), slopes.len());
}

#[test]
fn a_cliff_is_bare_rock_and_a_meadow_is_not() {
    // The rule that turns a height field into country: what the
    // ground is made of follows the shape it is in. Without it a
    // mountainside is turf at sixty degrees, which is the single
    // most obvious tell that a world was generated.
    let gen = WorldGen::new(1234);
    let mut steep_rock = 0;
    let mut steep = 0;
    let mut flat_soil = 0;
    let mut flat = 0;
    for (gx, gz, height, slope) in sweep(&gen) {
        // Above the shore band, which is deliberately sand however
        // steep it is -- see `surface_for` -- and out of the lakes, for
        // the same reason: a pond's bed is silt and sand on whatever
        // slope it has (`WorldGen::lake_bed`). That was always true of
        // the chunks; this only started seeing it when `surface_at`
        // learned to ask about lakes too.
        if height <= SEA_LEVEL + 2 || height < gen.water_level_at(gx, gz) {
            continue;
        }
        let top = gen.surface_at(gx, gz, height).top;
        if slope >= ROCK_SLOPE {
            steep += 1;
            steep_rock += (top == BLOCK_COBBLESTONE) as i32;
        } else if slope < 0.5 {
            flat += 1;
            // Dry turf is the savanna's grass; the sweep only started
            // meeting enough of it to notice when the savanna grew.
            flat_soil += matches!(
                top,
                BLOCK_GRASS
                    | crate::types::BLOCK_DRY_TURF
                    | BLOCK_DIRT
                    | BLOCK_SAND
                    | BLOCK_SNOW
            ) as i32;
        }
    }
    assert!(steep > 200, "only {steep} steep columns in the sweep -- nowhere is a cliff");
    assert_eq!(steep, steep_rock, "something other than rock on a cliff face");
    assert!(
        flat_soil * 100 / flat.max(1) > 95,
        "{}% of flat ground came out bare rock",
        100 - flat_soil * 100 / flat.max(1)
    );
}

#[test]
fn soil_is_deep_in_the_valleys_and_thin_on_the_slopes() {
    let flat = surface_for(SEA_LEVEL + 6, Biome::Plains, 0.2);
    let bank = surface_for(SEA_LEVEL + 6, Biome::Plains, 0.9);
    let cliff = surface_for(SEA_LEVEL + 6, Biome::Plains, 1.6);
    assert!(flat.soil > bank.soil, "a floodplain is no deeper than a bank");
    assert!(bank.soil > cliff.soil, "a bank is no deeper than a cliff");
    assert_eq!(cliff.top, BLOCK_COBBLESTONE);
    assert_eq!(flat.top, BLOCK_GRASS);
}

#[test]
fn nothing_loose_clings_to_a_steep_bank() {
    // Snow and sand are the two with no grip at all, and a beach
    // standing on its end is the shape a steep coast used to be.
    for biome in [Biome::SnowyPeaks, Biome::Desert, Biome::Beach] {
        let steep = surface_for(SEA_LEVEL + 12, biome, 0.9);
        assert_eq!(
            steep.top,
            BLOCK_COBBLESTONE,
            "{} kept its surface on a bank",
            biome.name()
        );
    }
    // ...but the shore itself is still sand, however abruptly the
    // ground behind it climbs: that is a beach at the foot of a
    // cliff, which is a real place.
    assert_eq!(surface_for(SEA_LEVEL + 1, Biome::Beach, 1.8).top, BLOCK_SAND);
}

#[test]
fn the_sea_floor_changes_with_the_depth_over_it() {
    // Sand in the surf, silt on the shelf, rock past the shelf
    // break. One sandy floor from the beach to the abyss is what
    // gave the old ocean away the moment anyone swam out.
    assert_eq!(surface_for(SEA_LEVEL - 1, Biome::Ocean, 0.0).top, BLOCK_SAND);
    assert_eq!(surface_for(SEA_LEVEL - 7, Biome::Ocean, 0.0).top, BLOCK_DIRT);
    assert_eq!(surface_for(SEA_LEVEL - 14, Biome::Ocean, 0.0).top, BLOCK_STONE);
}

#[test]
fn the_ocean_still_has_a_shelf_and_an_abyss_under_it() {
    // The spline shape rather than the surface: a shelf is only a
    // shelf if there is a lot of ground at shelf depth and a real
    // drop past it.
    let gen = WorldGen::new(1234);
    let (mut shelf, mut deep, mut wet) = (0, 0, 0);
    for (_, _, height, _) in sweep(&gen) {
        if height >= SEA_LEVEL {
            continue;
        }
        wet += 1;
        let depth = SEA_LEVEL - height;
        shelf += (2..=10).contains(&depth) as i32;
        deep += (depth > 12) as i32;
    }
    assert!(shelf * 5 > wet, "only {shelf} of {wet} wet columns are shelf");
    assert!(deep * 14 > wet, "only {deep} of {wet} wet columns are deep water");
}

// ---- the sea floor ----

/// Chunks whose middle column is open sea with a depth in `depths`,
/// nearest the origin first, up to `wanted` of them. Sampled every four
/// chunks out to three kilometres, so a coast is found in any seed.
fn sea_chunks(gen: &WorldGen, depths: std::ops::RangeInclusive<i32>, wanted: usize) -> Vec<ChunkPos> {
    let mut candidates = Vec::new();
    for cx in (-200..=200).step_by(4) {
        for cz in (-200..=200).step_by(4) {
            candidates.push((cx * cx + cz * cz, cx, cz));
        }
    }
    candidates.sort_unstable();
    let mut found = Vec::new();
    for (_, cx, cz) in candidates {
        let (gx, gz) = (cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
        let height = gen.height_at(gx, gz);
        if !depths.contains(&(SEA_LEVEL - height)) || gen.biome_from(gx, gz, height) != Biome::Ocean {
            continue;
        }
        found.push(ChunkPos::new(cx, cz));
        if found.len() >= wanted {
            break;
        }
    }
    found
}

#[test]
fn everything_growing_on_the_sea_bed_stands_on_ground_that_holds_it_under_open_water() {
    use crate::types::{block_kind, block_name, can_grow_on, is_liquid, stands_in_water, BLOCK_KELP, BLOCK_KELP_TOP};
    let mut grown = 0;
    for gen in [WorldGen::at_latitude(1337, 5), WorldGen::new(1337), WorldGen::at_latitude(7, 60)] {
        for pos in sea_chunks(&gen, 3..=40, 8) {
            let chunk = gen.generate_chunk(pos);
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    for y in 1..CHUNK_SIZE_Y - 1 {
                        let id = chunk.get(lx, y, lz);
                        // Growing, not standing: a swamp snag's drowned
                        // foot stands in water too, in a pool over the sea
                        // at the edge of a coast chunk, and it is not a
                        // plant of the sea bed.
                        if !stands_in_water(id) || crate::types::is_branch(id) {
                            continue;
                        }
                        grown += 1;
                        let (below, above) = (chunk.get(lx, y - 1, lz), chunk.get(lx, y + 1, lz));
                        let here = format!("{} at {pos:?} ({lx}, {y}, {lz})", block_name(id));
                        assert!(can_grow_on(id, below), "{here} stands on {}", block_name(below));
                        assert!((y as i32) < SEA_LEVEL, "{here} stands up through the waterline");
                        if id == BLOCK_KELP {
                            assert!(matches!(above, BLOCK_KELP | BLOCK_KELP_TOP), "{here} ends without a top");
                        } else {
                            assert!(
                                is_liquid(above) || block_kind(above) == BLOCK_ICE,
                                "{here} has {} over it",
                                block_name(above)
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(grown > 200, "only {grown} things grow on twenty-four chunks of sea bed");
}

#[test]
fn a_reef_grows_only_in_warm_shallow_sea_and_kelp_only_in_a_cool_one() {
    use crate::types::{
        block_kind, BLOCK_BRAIN_CORAL, BLOCK_FIRE_CORAL, BLOCK_KELP, BLOCK_KELP_TOP, BLOCK_SEA_FAN,
        BLOCK_STAGHORN_CORAL,
    };
    let count = |gen: &WorldGen| -> (usize, usize) {
        let (mut reef, mut kelp) = (0, 0);
        for pos in sea_chunks(gen, 3..=30, 16) {
            let chunk = gen.generate_chunk(pos);
            let (ox, oz) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
            let (px, pz) = gen.on_planet(ox, oz);
            let corners = gen.sea_warmth_corners(px, pz);
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let warmth = sea_warmth(corners, lx as i32, lz as i32);
                    let depth = SEA_LEVEL - gen.height_at(ox + lx as i32, oz + lz as i32);
                    for y in 0..CHUNK_SIZE_Y {
                        match block_kind(chunk.get(lx, y, lz)) {
                            BLOCK_BRAIN_CORAL | BLOCK_FIRE_CORAL | BLOCK_SEA_FAN | BLOCK_STAGHORN_CORAL => {
                                reef += 1;
                                assert!(warmth >= REEF_WARMTH, "a reef in water of warmth {warmth:.2}");
                                assert!(REEF_DEPTHS.contains(&depth), "a reef under {depth} blocks of sea");
                            }
                            BLOCK_KELP | BLOCK_KELP_TOP => {
                                kelp += 1;
                                assert!(
                                    (KELP_COLDEST..KELP_WARMEST).contains(&warmth),
                                    "kelp in water of warmth {warmth:.2}"
                                );
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        (reef, kelp)
    };
    let (tropical_reef, _) = count(&WorldGen::at_latitude(1337, 5));
    assert!(tropical_reef > 0, "no reef anywhere in a tropical sea");
    let (temperate_reef, temperate_kelp) = count(&WorldGen::new(1337));
    assert!(temperate_kelp > 0, "no kelp in a temperate sea");
    let (northern_reef, _) = count(&WorldGen::at_latitude(1337, 65));
    assert_eq!(northern_reef, 0, "a reef in the northern sea");
    println!("reef: tropics {tropical_reef}, temperate {temperate_reef}; kelp temperate {temperate_kelp}");
}

#[test]
fn a_boulder_on_the_sea_bed_is_whole_where_a_chunk_border_cuts_through_it() {
    // Every column the boulder rule names is stone in the chunk that
    // holds it -- read from the chunk, the one to its east and the one
    // to its south, so a boulder a border runs through is checked from
    // both sides of the border.
    let gen = WorldGen::new(1337);
    let (mut columns, mut on_a_border) = (0, 0);
    for pos in sea_chunks(&gen, 6..=40, 10) {
        for (dx, dz) in [(0, 0), (1, 0), (0, 1)] {
            let pos = ChunkPos::new(pos.x + dx, pos.z + dz);
            let chunk = gen.generate_chunk(pos);
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let (gx, gz) = (pos.x * CHUNK_SIZE_X as i32 + lx as i32, pos.z * CHUNK_SIZE_Z as i32 + lz as i32);
                    let floor = gen.height_at(gx, gz);
                    if floor >= SEA_LEVEL - 1 || gen.biome_from(gx, gz, floor) != Biome::Ocean {
                        continue;
                    }
                    let Some(tall) = gen.sea_boulder(gx, gz, SEA_LEVEL - floor) else {
                        continue;
                    };
                    for y in floor + 1..=floor + tall {
                        let id = chunk.get(lx, y as usize, lz);
                        assert!(
                            matches!(crate::ground::as_common(id), BLOCK_COBBLESTONE | BLOCK_GRANITE),
                            "a boulder cell at ({gx}, {y}, {gz}) holds {}",
                            crate::types::block_name(id)
                        );
                    }
                    columns += 1;
                    on_a_border += (lx == 0 || lx == CHUNK_SIZE_X - 1 || lz == 0 || lz == CHUNK_SIZE_Z - 1) as usize;
                }
            }
        }
    }
    assert!(columns > 20, "only {columns} boulder columns to check");
    println!("{columns} boulder columns checked, {on_a_border} of them on a chunk border");
}

#[test]
fn the_same_seed_lays_the_same_sea_bed_every_time() {
    let positions = sea_chunks(&WorldGen::at_latitude(99, 20), 3..=40, 4);
    assert!(!positions.is_empty(), "no sea near the origin of seed 99");
    for pos in positions {
        let first = WorldGen::at_latitude(99, 20).generate_chunk(pos);
        let second = WorldGen::at_latitude(99, 20).generate_chunk(pos);
        assert!(first.blocks == second.blocks, "the sea bed at {pos:?} came out two ways");
    }
}

#[test]
fn the_shelf_is_a_patchwork_rather_than_one_material() {
    use crate::types::{block_kind, block_name};
    let gen = WorldGen::new(1234);
    let mut tops: std::collections::HashMap<crate::types::BlockId, usize> = Default::default();
    let mut shelf = 0;
    for pos in sea_chunks(&gen, 4..=10, 16) {
        let chunk = gen.generate_chunk(pos);
        for lz in 0..CHUNK_SIZE_Z {
            for lx in 0..CHUNK_SIZE_X {
                let (gx, gz) = (pos.x * CHUNK_SIZE_X as i32 + lx as i32, pos.z * CHUNK_SIZE_Z as i32 + lz as i32);
                let floor = gen.height_at(gx, gz);
                if !(4..=10).contains(&(SEA_LEVEL - floor)) || gen.biome_from(gx, gz, floor) != Biome::Ocean {
                    continue;
                }
                shelf += 1;
                *tops.entry(block_kind(chunk.get(lx, floor as usize, lz))).or_default() += 1;
            }
        }
    }
    assert!(shelf > 500, "only {shelf} shelf columns sampled");
    let mut shares: Vec<(usize, &str)> =
        tops.iter().map(|(&id, &n)| (n * 100 / shelf, block_name(id))).collect();
    shares.sort_unstable_by(|a, b| b.cmp(a));
    println!("the shelf, of {shelf} columns: {shares:?}");
    assert!(shares[0].0 < 70, "the shelf is {}% {}", shares[0].0, shares[0].1);
    assert!(
        shares.iter().filter(|(share, _)| *share >= 5).count() >= 3,
        "the shelf is fewer than three materials: {shares:?}"
    );
}

/// What the sea floor is made of and what grows on it, by depth band and
/// by latitude, as shares of the sea columns sampled.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture what_the_sea_floor_is_made_of
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_the_sea_floor_is_made_of() {
    use crate::types::{
        block_kind, block_name, BLOCK_BRAIN_CORAL, BLOCK_FIRE_CORAL, BLOCK_KELP, BLOCK_KELP_TOP,
        BLOCK_SEAGRASS, BLOCK_SEA_FAN, BLOCK_SHELL, BLOCK_STAGHORN_CORAL,
    };
    for degrees in [5, 25, 45, 65] {
        let gen = WorldGen::at_latitude(1337, degrees);
        let mut bands: [std::collections::HashMap<&str, usize>; 3] = Default::default();
        let mut totals = [0usize; 3];
        let (mut sea, mut kelp, mut reef, mut grass, mut shells, mut boulders) = (0, 0, 0, 0, 0, 0);
        let (mut beds, mut mussels, mut stars) = (0usize, 0usize, 0usize);
        for pos in sea_chunks(&gen, 1..=40, 24) {
            let chunk = gen.generate_chunk(pos);
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let (gx, gz) = (pos.x * CHUNK_SIZE_X as i32 + lx as i32, pos.z * CHUNK_SIZE_Z as i32 + lz as i32);
                    let floor = gen.height_at(gx, gz);
                    let depth = SEA_LEVEL - floor;
                    if depth < 1 || gen.biome_from(gx, gz, floor) != Biome::Ocean {
                        continue;
                    }
                    sea += 1;
                    let band = if depth <= 3 { 0 } else if depth <= 10 { 1 } else { 2 };
                    totals[band] += 1;
                    *bands[band].entry(block_name(chunk.get(lx, floor as usize, lz))).or_default() += 1;
                    let over = block_kind(chunk.get(lx, floor as usize + 1, lz));
                    // **The bed is the floor cell**, not the one over it
                    // (`types::BLOCK_MUSSEL_BED`), so it is counted off
                    // `ground` where everything else here is counted off
                    // `over`.
                    let ground = chunk.get(lx, floor as usize, lz);
                    if crate::types::block_kind(ground) == crate::types::BLOCK_MUSSEL_BED {
                        beds += 1;
                        mussels += usize::from(crate::shore::mussels_in(ground));
                    }
                    match over {
                        BLOCK_KELP | BLOCK_KELP_TOP => kelp += 1,
                        BLOCK_BRAIN_CORAL | BLOCK_FIRE_CORAL | BLOCK_SEA_FAN | BLOCK_STAGHORN_CORAL => reef += 1,
                        BLOCK_SEAGRASS => grass += 1,
                        BLOCK_SHELL => shells += 1,
                        crate::types::BLOCK_STARFISH => stars += 1,
                        BLOCK_COBBLESTONE | BLOCK_GRANITE => boulders += 1,
                        _ => {}
                    }
                }
            }
        }
        let pct = |n: usize| n as f64 * 100.0 / sea.max(1) as f64;
        println!(
            "{degrees}N: {sea} sea columns -- kelp {:.1}% reef {:.1}% seagrass {:.1}% shells {:.1}% boulders {:.1}%",
            pct(kelp),
            pct(reef),
            pct(grass),
            pct(shells),
            pct(boulders)
        );
        println!("    mussel beds {beds} ({mussels} mussels, {:.2}% of sea), starfish {stars} ({:.2}%)", pct(beds), pct(stars));
        for (name, (band, total)) in ["surf", "shelf", "deep"].iter().zip(bands.iter().zip(totals)) {
            let mut shares: Vec<(usize, &str)> = band.iter().map(|(&b, &n)| (n * 100 / total.max(1), b)).collect();
            shares.sort_unstable_by(|a, b| b.cmp(a));
            println!("    {name} ({total}): {shares:?}");
        }
    }
}

#[test]
fn a_worn_lowland_is_smoother_than_a_young_upland() {
    // The roughness term. Uniform detail everywhere is the other
    // tell of a height field built out of octaves: a floodplain
    // with the same texture as a ridge line.
    let gen = WorldGen::new(7);
    let mut worn = (0.0f32, 0);
    let mut young = (0.0f32, 0);
    for (gx, gz, height, slope) in sweep(&gen) {
        if height < SEA_LEVEL + 3 {
            continue;
        }
        // `unworn` is the same mask the mountains are built with.
        let erosion = gen.erosion(gx, gz);
        if erosion > 0.4 {
            worn = (worn.0 + slope, worn.1 + 1);
        } else if erosion < -0.2 {
            young = (young.0 + slope, young.1 + 1);
        }
    }
    assert!(worn.1 > 100 && young.1 > 100, "the sweep found no country to compare");
    let (worn, young) = (worn.0 / worn.1 as f32, young.0 / young.1 as f32);
    assert!(
        young > worn * 1.5,
        "worn ground averages {worn:.2} blocks of slope against {young:.2} for young ground"
    );
}
