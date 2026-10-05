use super::super::*;
use super::*;
use crate::types::is_branch;

/// **The written-out turns are the turns.** A digit dropped from the table
/// is an octave turned a little the wrong way, which nothing else would
/// ever notice.
#[test]
fn the_turns_are_the_angles_they_say_they_are() {
    for (octave, &(sin, cos)) in TURNS.iter().enumerate() {
        let (s, c) = (0.61 + octave as f64 * 1.37).sin_cos();
        assert!((s - sin).abs() < 1e-12 && (c - cos).abs() < 1e-12, "octave {octave} is turned ({sin}, {cos}), not ({s}, {c})");
    }
}

/// **A slow field read between its lattice points is the field.** The
/// lattice exists for speed (`SLOW_STEP`); a field read off it that
/// strayed from the noise would move a coast or a province boundary for
/// no reason a player could find.
#[test]
fn the_slow_fields_read_between_the_lattice_are_the_fields_themselves() {
    let gen = WorldGen::new(1337);
    for i in 0..2_000 {
        let gx = (hash2(i, 7, 0x51) % 400_000) as i32 - 200_000;
        let gz = (hash2(i, 9, 0x52) % 400_000) as i32 - 200_000;
        let (read, exact) = (gen.slow(gx, gz), gen.slow_exact(gx, gz));
        // Gain on the basin: a shift of the basin moves the coast by
        // itself times `BASIN_GAIN` in units of the coast field.
        assert!((read[SLOW_BASIN] - exact[SLOW_BASIN]).abs() * BASIN_GAIN < 0.01, "the basin at {gx},{gz}");
        for field in [SLOW_HIGHLAND, SLOW_WEATHER, SLOW_RAIN] {
            assert!((read[field] - exact[field]).abs() < 1e-3, "field {field} at {gx},{gz}");
        }
        assert!((read[SLOW_ROLLING] - exact[SLOW_ROLLING]).abs() < 0.01, "the rolling land at {gx},{gz}");
    }
}

/// **The promise every slow field makes to a new player.** The zone's
/// climate at spawn, a coast at the origin, middling hills round it: all
/// three rest on each slow field being exactly zero at the origin, and a
/// field read at a fractional offset -- one refactor away -- would move
/// every spawn in the world without failing anything else.
#[test]
fn every_slow_field_is_nothing_at_the_origin_whatever_the_seed() {
    for seed in [0u32, 1, 7, 1337, 99_999, u32::MAX] {
        let gen = WorldGen::new(seed);
        assert!(gen.basin(0, 0).abs() < 1e-12, "seed {seed}: the basin is {} at the origin", gen.basin(0, 0));
        assert!((gen.highland(0, 0) - HIGHLAND_AT_HOME).abs() < 1e-12, "seed {seed}: the origin is not middling country");
        assert!(gen.weather_mix(0, 0, 0.0).abs() < 1e-12, "seed {seed}: a weather province sits on the origin");
        assert!(gen.rain_mix(0, 0, 0.0).abs() < 1e-12, "seed {seed}: a rain province sits on the origin");
    }
}

/// **...and a river is the one thing that must not be.** A river field
/// zero at the origin puts every order's channel through every spawn, and
/// the great river's floodplain five kilometres wide under it: the first
/// version flattened the country round the origin of every seed.
#[test]
fn no_order_of_river_is_drawn_through_the_origin_of_every_world() {
    let courses = super::super::landforms::LANDFORM_RIVERS;
    for order in EARTH_RIVERS.iter().chain(courses.iter()) {
        let through = [0u32, 1, 7, 1337, 99_999]
            .iter()
            .filter(|&&seed| WorldGen::new(seed).river_field(order, 0.0, 0.0).abs() < 1e-6)
            .count();
        assert_eq!(through, 0, "the order at {} runs through the origin of {through} worlds", order.frequency);
    }
}

/// **An old world is drawn by the arithmetic it was drawn by.** Every
/// hook the Earth's scale added answers the regional number exactly in a
/// regional world -- not nearly, exactly, because a height one block off
/// under a saved house is a house with a step in its floor.
#[test]
fn a_world_from_before_the_earth_scale_is_given_none_of_it() {
    let old = WorldGen::with_scale(1337, Preset::Normal, Zone::Temperate, Scale::Regional);
    for (gx, gz) in [(0, 0), (12_345, -6_789), (-300_000, 250_000), (1_500_000, 40)] {
        let highland = old.highland(gx, gz);
        assert_eq!(old.basin(gx, gz).to_bits(), 0.0f64.to_bits());
        assert_eq!(highland.to_bits(), HIGHLAND_AT_HOME.to_bits());
        assert_eq!(old.relief_amplitude(highland).to_bits(), 80.0f64.to_bits());
        assert_eq!(old.unworn_lean(highland).to_bits(), 0.0f64.to_bits());
        assert_eq!(old.rolling(gx, gz, highland).to_bits(), 0.0f64.to_bits());
        assert_eq!(old.mosaic_wetness(gx, gz, SEA_LEVEL + 3).to_bits(), 0.0f64.to_bits());
        assert_eq!(old.weather_mix(gx, gz, 0.3).to_bits(), 0.3f64.to_bits());
        assert_eq!(old.rain_mix(gx, gz, -0.4).to_bits(), (-0.4f64).to_bits());
        assert_eq!(old.soft_ceiling(250.0).to_bits(), 250.0f64.to_bits());
        assert!(old.wide_lake_near(gx, gz).is_none() && !old.wide_lake_within(gx, gz, 100));
        assert!(old.pond_offered(gx.div_euclid(LAKE_CELL), gz.div_euclid(LAKE_CELL)), "a regional pond was thinned");
    }
    for (gx, gz) in [(0, 0), (4_321, -987), (-80_000, 60_000)] {
        let continent = old.continent_on(gx, gz, 0.0).clamp(-1.0, 1.0);
        assert_eq!(old.inland(gx, gz, old.basin(gx, gz)).to_bits(), continent.to_bits());
    }
    for continent in [-1.0, -0.3, 0.0, 0.7, 1.0] {
        assert_eq!(old.coast_profile(continent, 0.0).to_bits(), spline(CONTINENT_SPLINE, continent).to_bits());
        assert_eq!(old.basin_lift(0.0).to_bits(), 0.0f64.to_bits());
    }
    assert_eq!(old.river_orders(), &REGIONAL_RIVERS);
    assert_eq!(REGIONAL_RIVERS[0].valley, 49.0, "the regional valley is seven times seven");
    for &biome in Biome::ALL {
        let (shortest, tallest, _) = biome.tree_shape();
        assert_eq!(old.trunks(biome, (shortest, tallest)), (shortest, tallest), "{}", biome.name());
    }
    assert_eq!(old.old_trunks(), (OLD_TRUNK_SHORTEST, OLD_TRUNK_TALLEST));
    assert_ne!(old.key(), WorldGen::new(1337).key(), "an old world and a new one would share tiles");
}

/// **The cull may never skip a column a river reaches.** It skips the
/// slope where the field is further from zero than the valley is wide
/// times the steepest the field can be; a field steeper than the bound
/// somewhere is a river that ends in a straight line across its own
/// valley. Measured on the field's true slope, over every order, with a
/// fifth of the bound to spare.
#[test]
fn the_river_cull_is_steeper_than_the_river_field_ever_gets() {
    let gen = WorldGen::new(4242);
    let courses = super::super::landforms::LANDFORM_RIVERS;
    for order in REGIONAL_RIVERS.iter().chain(EARTH_RIVERS.iter()).chain(courses.iter()) {
        let step = 0.001 / order.frequency;
        let mut steepest = 0.0f64;
        for i in 0..200_000 {
            // Scattered over a thousand lattice cells either way.
            let x = (f64::from(hash2(i, 3, 0x51) % 2_000_000) / 1_000.0 - 1_000.0) / order.frequency;
            let z = (f64::from(hash2(i, 5, 0x52) % 2_000_000) / 1_000.0 - 1_000.0) / order.frequency;
            let sx = (gen.river_field(order, x + step, z) - gen.river_field(order, x - step, z)) / (2.0 * step);
            let sz = (gen.river_field(order, x, z + step) - gen.river_field(order, x, z - step)) / (2.0 * step);
            steepest = steepest.max((sx * sx + sz * sz).sqrt() / order.frequency);
        }
        println!("an order at {}: steepest {steepest:.3} per unit of frequency", order.frequency);
        assert!(
            steepest < RIVER_SLOPE_BOUND * 0.8,
            "the field of the order at {} is {steepest:.3} steep, over the cull's bound of {RIVER_SLOPE_BOUND}",
            order.frequency
        );
    }
}

/// **Oceans and continents are hundreds of kilometres, and the origin is
/// on the coast between them.** Along lines sixteen hundred kilometres
/// long the sign of the basin runs for hundreds of kilometres at a time;
/// and a new player can see the sea from where they wake.
#[test]
fn the_sea_and_the_land_run_for_hundreds_of_kilometres_and_a_new_player_wakes_on_a_coast() {
    for seed in [1337u32, 7, 99] {
        let gen = WorldGen::new(seed);
        let (mut runs, mut samples) = (0usize, 0usize);
        for line in 0..6 {
            let across = (line - 3) * 230_000 + 7_000;
            let signs: Vec<bool> = (0..800)
                .map(|i| {
                    let along = -800_000 + i * 2_000;
                    let (gx, gz) = if line % 2 == 0 { (along, across) } else { (across, along) };
                    gen.basin(gx, gz) > 0.0
                })
                .collect();
            runs += 1 + signs.windows(2).filter(|w| w[0] != w[1]).count();
            samples += signs.len();
        }
        let mean_km = (samples * 2) as f64 / runs as f64;
        assert!(mean_km > 150.0, "seed {seed}: sea and land change every {mean_km:.0} km");

        let (sx, sz) = gen.spawn_column();
        let sea = (1..=30).any(|out| {
            (0..16).any(|heading| {
                let angle = f64::from(heading) / 16.0 * std::f64::consts::TAU;
                let (gx, gz) = (sx + (angle.cos() * f64::from(out * 100)) as i32, sz + (angle.sin() * f64::from(out * 100)) as i32);
                let height = gen.height_at(gx, gz);
                height < SEA_LEVEL && gen.biome_from(gx, gz, height) == Biome::Ocean
            })
        });
        assert!(sea, "seed {seed}: no sea within three kilometres of the spawn at {sx},{sz}");
    }
}

/// **A forest country and an open one are provinces, and neither is one
/// colour.** Along walks of six hundred kilometres the commonest cover of
/// each ten-kilometre stretch -- wood or open ground -- holds for tens of
/// kilometres at a time; and the biome underfoot still changes every few
/// hundred metres, because a forest has glades and a steppe has groves.
#[test]
fn a_forest_country_and_an_open_one_are_provinces_with_glades_and_groves_in_them() {
    const STEP: i32 = 100;
    const WINDOW: usize = 100;
    let probe = SEA_LEVEL + 8;
    for seed in [1337u32, 7] {
        let gen = WorldGen::new(seed);
        let (mut stretches, mut stretch_runs, mut steps, mut biome_runs) = (0usize, 0usize, 0usize, 0usize);
        for line in 0..4 {
            let across = (line - 2) * 150_000 + 3_000;
            let walk: Vec<Biome> = (0..6_000)
                .map(|i| {
                    let along = -300_000 + i * STEP;
                    let (gx, gz) = if line % 2 == 0 { (along, across) } else { (across, along) };
                    gen.land_biome(gx, gz, probe)
                })
                .collect();
            let wooded: Vec<bool> = walk
                .chunks(WINDOW)
                .map(|window| {
                    let wood = window.iter().filter(|b| matches!(b, Biome::Forest | Biome::BirchForest | Biome::Taiga | Biome::Swamp)).count();
                    wood * 2 > window.len()
                })
                .collect();
            stretches += wooded.len();
            stretch_runs += 1 + wooded.windows(2).filter(|w| w[0] != w[1]).count();
            steps += walk.len();
            biome_runs += 1 + walk.windows(2).filter(|w| w[0] != w[1]).count();
        }
        let province_km = (stretches * WINDOW) as f64 * f64::from(STEP) / 1_000.0 / stretch_runs as f64;
        let biome_m = steps as f64 * f64::from(STEP) / biome_runs as f64;
        println!("seed {seed}: the wooded or open stretch holds for {province_km:.0} km, the biome for {biome_m:.0} m");
        assert!(province_km >= 30.0, "seed {seed}: a province is only {province_km:.0} km");
        assert!(biome_m <= 2_000.0, "seed {seed}: a province is one colour for {biome_m:.0} m at a time");
    }
}

/// Every island group of a seed in a square of cells round the origin,
/// with the cell it is in.
fn island_groups(gen: &WorldGen, cells: i32) -> Vec<IslandGroup> {
    let mut out = Vec::new();
    for cz in -cells..cells {
        for cx in -cells..cells {
            if let Some(group) = gen.island_candidate(cx, cz).and_then(|candidate| gen.island_group(cx, cz, candidate)) {
                out.push(group);
            }
        }
    }
    out
}

/// **"Сделай острова в океане."** Over the open ocean of two seeds there
/// are lone islands and archipelagos; an island of any size is dry land in
/// the middle and a beach -- sand, or stone in a cold sea -- where a walk
/// out from its middle meets the water; and a few kilometres from any
/// island the abyss is as deep as `ABYSS_DROP` made it.
#[test]
fn islands_rise_from_the_abyss_with_beaches_and_the_abyss_is_deep_away_from_them() {
    let (mut groups_seen, mut islands_seen, mut beached, mut walked, mut abyss) = (0usize, 0usize, 0usize, 0usize, 0usize);
    for seed in [1337u32, 7] {
        let gen = WorldGen::new(seed);
        let groups = island_groups(&gen, 40);
        groups_seen += groups.len();
        for group in groups.iter().take(12) {
            for island in &group.islands[..group.count] {
                islands_seen += 1;
                let (ix, iz) = (island.x.round() as i32, island.z.round() as i32);
                if island.radius < 60.0 || !gen.on_island(ix, iz) {
                    continue;
                }
                assert!(gen.height_at(ix, iz) >= SEA_LEVEL, "seed {seed}: the middle of an island at {ix},{iz} is under water");
                for heading in 0..8 {
                    let angle = f64::from(heading) / 8.0 * std::f64::consts::TAU;
                    let at = |out: i32| (ix + (angle.cos() * f64::from(out)).round() as i32, iz + (angle.sin() * f64::from(out)).round() as i32);
                    let Some(last) = (1..2_000).take_while(|&out| {
                        let (gx, gz) = at(out);
                        gen.height_at(gx, gz) >= SEA_LEVEL
                    }).last() else {
                        continue;
                    };
                    let (gx, gz) = at(last);
                    let height = gen.height_at(gx, gz);
                    // A river mouth or a cliff can meet the water too;
                    // most of a shore is a beach.
                    walked += 1;
                    beached += usize::from(gen.biome_from(gx, gz, height) == Biome::Beach);
                }
            }
            // Out past the group, where nothing of it reaches, over the
            // deep: as deep as the open ocean ever was.
            let centre = group.islands[..group.count].iter().fold((0.0, 0.0), |a, i| (a.0 + i.x / group.count as f64, a.1 + i.z / group.count as f64));
            for (dx, dz) in [(6_000, 0), (-6_000, 0), (0, 6_000), (0, -6_000)] {
                let (gx, gz) = (centre.0 as i32 + dx, centre.1 as i32 + dz);
                if gen.island_field(gx, gz).is_some() || gen.open_sea(gx, gz, gen.basin(gx, gz)) > ABYSS_TO {
                    continue;
                }
                abyss += 1;
                let depth = SEA_LEVEL - gen.height_at(gx, gz);
                assert!(depth > 40, "seed {seed}: the ocean six kilometres from an island at {gx},{gz} is {depth} deep");
            }
        }
    }
    assert!(groups_seen >= 20, "only {groups_seen} island groups under two seeds' thousand-kilometre squares");
    assert!(islands_seen >= 40, "only {islands_seen} islands in the groups looked at");
    assert!(walked >= 40, "only {walked} walks off an island's middle reached its shore");
    assert!(beached * 3 >= walked * 2, "{beached} of {walked} walks off an island reached a beach");
    assert!(abyss >= 10, "only {abyss} samples of the abyss round the islands");
}

/// **No island is the view from a new player's beach.** For every zone,
/// the nearest island to where six seeds wake is a voyage away, and the
/// spawn is not on one.
#[test]
fn no_island_lies_within_sight_of_where_a_player_wakes() {
    for &zone in Zone::ALL {
        for seed in 0..6u32 {
            let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
            let (sx, sz) = gen.spawn_column();
            let (px, pz) = (sx.wrapping_add(gen.planet_origin().0), sz.wrapping_add(gen.planet_origin().1));
            assert!(!gen.on_island(px, pz), "{} seed {seed} wakes on an island", zone.name());
            for cz in (pz - 20_000).div_euclid(ISLAND_CELL)..=(pz + 20_000).div_euclid(ISLAND_CELL) {
                for cx in (px - 20_000).div_euclid(ISLAND_CELL)..=(px + 20_000).div_euclid(ISLAND_CELL) {
                    let Some(group) = gen.island_candidate(cx, cz).and_then(|candidate| gen.island_group(cx, cz, candidate)) else {
                        continue;
                    };
                    for island in &group.islands[..group.count] {
                        let far = (island.x - f64::from(px)).hypot(island.z - f64::from(pz));
                        assert!(far > 8_000.0, "{} seed {seed}: an island {far:.0} blocks from where the player wakes", zone.name());
                    }
                }
            }
        }
    }
}

/// **A mountain belt stands high and a lowland does not.** Where the
/// country is the crest of a belt a good share of the land is over the
/// mountain line and some of it far over; where it is a lowland almost
/// none is.
#[test]
fn a_mountain_belt_stands_high_and_a_lowland_does_not() {
    let gen = WorldGen::new(1337);
    let (mut high, mut high_over, mut high_peak) = (0usize, 0usize, i32::MIN);
    let (mut low, mut low_over) = (0usize, 0usize);
    for cz in -100..100 {
        for cx in -100..100 {
            let (gx, gz) = (cx * 10_000 + 1_234, cz * 10_000 - 777);
            let highland = gen.highland(gx, gz);
            let crest = highland > 0.9;
            if !crest && highland > 0.3 || (crest && high > 4_000) || (!crest && low > 4_000) {
                continue;
            }
            for dz in (-1_000..=1_000).step_by(500) {
                for dx in (-1_000..=1_000).step_by(500) {
                    let height = gen.height_at(gx + dx, gz + dz);
                    if height < SEA_LEVEL {
                        continue;
                    }
                    if crest {
                        high += 1;
                        high_over += usize::from(height > SEA_LEVEL + 42);
                        high_peak = high_peak.max(height);
                    } else {
                        low += 1;
                        low_over += usize::from(height > SEA_LEVEL + 42);
                    }
                }
            }
        }
    }
    assert!(high > 200 && low > 200, "the sweep found {high} crest and {low} lowland columns of land");
    let (high_share, low_share) = (high_over as f64 / high as f64, low_over as f64 / low as f64);
    println!("crest: {:.0}% over the mountain line, highest {high_peak}; lowland: {:.1}%", high_share * 100.0, low_share * 100.0);
    assert!(high_share > 0.25, "a mountain belt is only {:.0}% over the mountain line", high_share * 100.0);
    assert!(high_peak > SEA_LEVEL + 110, "the highest crest in the sweep is {high_peak}");
    assert!(low_share < 0.03, "a lowland is {:.1}% over the mountain line", low_share * 100.0);
}

/// **A brook is a stride, a river a swim, a great river a crossing.**
/// Where each order's field crosses zero in water, the water is walked
/// across along the field's slope -- square to the channel -- and the
/// middle width of each order has to be the width its order promises.
#[test]
fn a_brook_a_river_and_a_great_river_are_each_as_wide_as_their_order() {
    let gen = WorldGen::new(1337);
    let wet = |gx: i32, gz: i32| gen.height_at(gx, gz) < SEA_LEVEL;
    let orders = gen.river_orders();
    for (index, (order, (narrowest, widest))) in orders.iter().zip([(100, 300), (15, 60), (2, 6)]).enumerate() {
        let stride = (0.02 / order.frequency).max(4.0);
        let mut widths: Vec<i32> = Vec::new();
        // A brook's zero inside a great river's water is the great
        // river's width; only crossings outside every wider order's
        // valley say anything about this order.
        let wider = &orders[..index];
        'lines: for line in 0..40 {
            let z = f64::from(line * 7_919 - 150_000);
            let mut last = gen.river_field(order, -400_000.0, z);
            let mut x = -400_000.0;
            while x < 400_000.0 {
                x += stride;
                let field = gen.river_field(order, x, z);
                if (field > 0.0) == (last > 0.0) {
                    last = field;
                    continue;
                }
                last = field;
                let (gx, gz) = (x as i32, z as i32);
                if !wet(gx, gz) || gen.biome_at(gx, gz) != Biome::River {
                    continue;
                }
                // Inside a wider order's valley, by the distance to its
                // line rather than the cull's bound: a brook of the
                // landforms runs only near its river (`landforms::
                // tributary_reach`), all of it inside the cull's reach,
                // so the bound left nothing but the lakes to measure.
                let inside = |w: &RiverOrder| {
                    let f = gen.river_field(w, x, z);
                    let gx = gen.river_field(w, x + 1.0, z) - f;
                    let gz = gen.river_field(w, x, z + 1.0) - f;
                    f.abs() / (gx * gx + gz * gz).sqrt().max(f64::EPSILON) <= w.valley
                };
                if wider.iter().any(inside) {
                    continue;
                }
                // ...and this order's own channel, not a pond or a wide
                // lake the line happens to cross.
                let (px, pz) = (x.round() as i32, z.round() as i32);
                if gen.river(order, px, pz, gen.land_before_rivers(px, pz).0).channel < 0.5 {
                    continue;
                }
                let e = 1.0;
                let sx = gen.river_field(order, x + e, z) - gen.river_field(order, x - e, z);
                let sz = gen.river_field(order, x, z + e) - gen.river_field(order, x, z - e);
                let length = (sx * sx + sz * sz).sqrt().max(f64::EPSILON);
                let (ux, uz) = (sx / length, sz / length);
                let reach = |sign: f64| {
                    (1..600).take_while(|&d| wet((x + ux * sign * f64::from(d)) as i32, (z + uz * sign * f64::from(d)) as i32)).count() as i32
                };
                widths.push(1 + reach(1.0) + reach(-1.0));
                if widths.len() >= 15 {
                    break 'lines;
                }
            }
        }
        widths.sort_unstable();
        println!("order at {}: {} crossings, widths {widths:?}", order.frequency, widths.len());
        assert!(widths.len() >= 3, "only {} crossings of the order at {}", widths.len(), order.frequency);
        let middle = widths[widths.len() / 2];
        assert!(
            (narrowest..=widest).contains(&middle),
            "the order at {} is {middle} wide in the middle, not {narrowest}..={widest}",
            order.frequency
        );
    }
}

/// **A wide lake is a closed basin, as a pond is**, proved the same way:
/// every cell of its water has ground or water beside it and under it in
/// the generated blocks, or it drains on the first tick.
///
/// The smallest lake near the origin of three seeds in the blocks, because
/// a lake of seven hundred metres is two thousand chunks; and then every
/// lake found, large ones included, column by column from the height and
/// the waterline the chunks are built from -- which is where a sill that
/// failed to rise or a skirt that dug under the water would show.
#[test]
fn a_wide_lake_holds_its_water_like_a_pond() {
    let mut checked = 0usize;
    let mut columns = 0usize;
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        let lakes: Vec<Lake> = (-6..6).flat_map(|cz| (-6..6).map(move |cx| (cx, cz))).filter_map(|(cx, cz)| gen.wide_lake_site(cx, cz)).collect();
        for lake in &lakes {
            // The water a chunk puts in a column: its lake's level over the
            // lake's footprint, the sea's elsewhere (`build_column_tile`).
            let wet = |gx: i32, gz: i32| {
                let level = gen.lake_near(gx, gz).map_or(SEA_LEVEL, |(near, _)| near.water);
                level == lake.water && gen.height_at(gx, gz) < level
            };
            let edge = wide_edge(lake.radius) + 1;
            for gz in lake.centre_z - edge..=lake.centre_z + edge {
                for gx in lake.centre_x - edge..=lake.centre_x + edge {
                    if !wet(gx, gz) {
                        continue;
                    }
                    columns += 1;
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        assert!(
                            wet(gx + dx, gz + dz) || gen.height_at(gx + dx, gz + dz) >= lake.water,
                            "seed {seed}: the wide lake at {},{} (radius {}) spills from {gx},{gz} to the column beside it, at {} under water at {}",
                            lake.centre_x,
                            lake.centre_z,
                            lake.radius,
                            gen.height_at(gx + dx, gz + dz),
                            lake.water
                        );
                    }
                }
            }
        }
        let Some(lake) = lakes.iter().min_by_key(|lake| lake.radius) else {
            continue;
        };
        let reach = wide_edge(lake.radius) + 2;
        let mut chunks = std::collections::HashMap::new();
        for tz in (lake.centre_z - reach).div_euclid(TILE)..=(lake.centre_z + reach).div_euclid(TILE) {
            for tx in (lake.centre_x - reach).div_euclid(TILE)..=(lake.centre_x + reach).div_euclid(TILE) {
                chunks.insert((tx, tz), gen.generate_chunk(ChunkPos::new(tx, tz)));
            }
        }
        let get = |gx: i32, y: i32, gz: i32| {
            chunks
                .get(&(gx.div_euclid(TILE), gz.div_euclid(TILE)))
                .map(|chunk| chunk.get(gx.rem_euclid(TILE) as usize, y as usize, gz.rem_euclid(TILE) as usize))
        };
        let edge = wide_edge(lake.radius) + 1;
        for gz in lake.centre_z - edge..=lake.centre_z + edge {
            for gx in lake.centre_x - edge..=lake.centre_x + edge {
                for y in SEA_LEVEL + 1..=lake.water {
                    if get(gx, y, gz) != Some(BLOCK_WATER) {
                        continue;
                    }
                    checked += 1;
                    for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
                        assert_ne!(
                            get(gx + dx, y + dy, gz + dz),
                            Some(BLOCK_AIR),
                            "seed {seed}: the wide lake at {},{} has water at {gx},{y},{gz} beside air",
                            lake.centre_x,
                            lake.centre_z
                        );
                    }
                }
            }
        }
    }
    assert!(checked > 2_000, "only {checked} cells of wide lake water in three seeds");
    assert!(columns > 50_000, "only {columns} columns of wide lake water in three seeds");
}

/// **A lake is as big as a lake and a pond as big as a pond**, a block a
/// metre: every wide lake found over two hundred square kilometres of
/// three seeds is eighty metres of water or more and five deep or more, a
/// few are more than half a kilometre, and every pond is ten to forty.
#[test]
fn a_lake_is_hundreds_of_metres_across_and_a_pond_tens() {
    let (mut wide, mut large) = (0usize, 0usize);
    for seed in [1337u32, 42, 7] {
        let gen = WorldGen::new(seed);
        for cz in -8..8 {
            for cx in -8..8 {
                let Some(lake) = gen.wide_lake_site(cx, cz) else {
                    continue;
                };
                wide += 1;
                large += usize::from(lake.radius >= 250);
                assert!(lake.radius * 2 >= 80 && lake.depth >= 5, "seed {seed}: a lake {} across and {} deep", lake.radius * 2, lake.depth);
            }
        }
        for cz in -20..20 {
            for cx in -20..20 {
                if let Some(pond) = gen.lake_site(cx, cz) {
                    assert!((10..=40).contains(&(pond.radius * 2 + 1)), "seed {seed}: a pond {} across", pond.radius * 2 + 1);
                }
            }
        }
    }
    assert!(wide >= 10, "only {wide} lakes in three seeds' six hundred square kilometres");
    assert!(large >= 1, "not one lake of half a kilometre in {wide}");
}

/// **A tree is as tall as its kind.** In the woods the generator actually
/// grows, the trunks standing on each kind's ground reach the heights
/// `WorldGen::trunks` promises -- measured in the blocks, as the column of
/// wood straight up from the root, which is what a player cuts. An oak's
/// is its trunk and branch height and the leader out of the top, nine to
/// fourteen; a fir's is its trunk, ten to fourteen.
///
/// Not the acacia, whose stem is two or three pieces straight and then
/// crooked sideways: a straight column is not its height, and the plate
/// is the acacia tests' business.
#[test]
fn a_tree_of_the_earth_is_as_tall_as_its_kind() {
    for (biome, shortest, tallest) in [(Biome::Forest, 9, 14), (Biome::Taiga, 10, 14)] {
        let gen = crate::worldgen::tests::world_for(1337, biome);
        let mut trunks: Vec<i32> = Vec::new();
        // Two dozen chunks: a savanna's acacias stand in groves with open
        // grass between, and six chunks of it held eight trees.
        for chunk in crate::worldgen::tests::chunks_in(&gen, biome, 24) {
            let (ox, oz) = (chunk.pos.x * CHUNK_SIZE_X as i32, chunk.pos.z * CHUNK_SIZE_Z as i32);
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let (gx, gz) = (ox + lx as i32, oz + lz as i32);
                    let ground = gen.height_at(gx, gz);
                    if gen.biome_at(gx, gz) != biome || ground + 1 >= CHUNK_SIZE_Y as i32 {
                        continue;
                    }
                    let wood = |y: i32| {
                        let id = chunk.get(lx, y as usize, lz);
                        crate::wood::is_log(id) || is_branch(id)
                    };
                    if !wood(ground + 1) {
                        continue;
                    }
                    let height = (ground + 1..CHUNK_SIZE_Y as i32).take_while(|&y| wood(y)).count() as i32;
                    trunks.push(height);
                }
            }
        }
        trunks.sort_unstable();
        assert!(trunks.len() >= 5, "only {} trunks found standing in {}", trunks.len(), biome.name());
        let middle = trunks[trunks.len() / 2];
        println!("{}: {} trunks, middle {middle}, from {} to {}", biome.name(), trunks.len(), trunks[0], trunks[trunks.len() - 1]);
        assert!(
            (shortest..=tallest).contains(&middle),
            "the middle trunk of {} is {middle}, not {shortest}..={tallest}",
            biome.name()
        );
    }
}
