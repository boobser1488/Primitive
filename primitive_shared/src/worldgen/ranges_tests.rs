//! The planet's relief, tested and photographed: the ranges lie in chains,
//! the lowland is mostly ground a field can be laid on, the continents are
//! green where the Earth's are, and the ice ends where the land and the sea
//! say. See `ranges`.

use super::planet::PlanetMap;
use super::*;

fn planet(seed: u32, size: PlanetSize) -> WorldGen {
    WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, size)
}

/// Where a probe writes its pictures: `PRIMITIVE_PROBE_DIR`, or the system's
/// temporary directory. And the word put on the end of every file name,
/// `PRIMITIVE_PROBE_TAG` -- `before` and `after` of the same probe, side by
/// side in one directory.
fn probe_out(name: &str) -> std::path::PathBuf {
    let dir = std::env::var("PRIMITIVE_PROBE_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    std::fs::create_dir_all(&dir).expect("a directory for the pictures");
    let tag = std::env::var("PRIMITIVE_PROBE_TAG").unwrap_or_else(|_| "now".into());
    dir.join(format!("{name}-{tag}.png"))
}

/// Which biomes read as dry country from orbit: the tan of a desert and the
/// dead wood's brown. A savanna is a grassland with trees in it and a steppe
/// is grass; both are drawn as the green-gold they are.
fn dry(biome: Biome) -> bool {
    matches!(biome, Biome::Desert | Biome::DeadForest)
}

/// How much of the land of an overview is each kind of country, ice aside:
/// dry, green, cold, mountain.
fn land_shares(map: &PlanetMap) -> (f64, f64, f64, f64, usize) {
    let land: Vec<_> = map.cells.iter().filter(|c| c.land && c.biome != Biome::IceSheet).collect();
    let share = |f: &dyn Fn(Biome) -> bool| land.iter().filter(|c| f(c.biome)).count() as f64 / land.len().max(1) as f64;
    (
        share(&|b| dry(b)),
        share(&|b| {
            matches!(
                b,
                Biome::Plains | Biome::Steppe | Biome::Hills | Biome::Forest | Biome::BirchForest | Biome::Swamp | Biome::Savanna
            )
        }),
        share(&|b| matches!(b, Biome::Taiga | Biome::Tundra | Biome::Bog)),
        share(&|b| matches!(b, Biome::Mountains | Biome::SnowyPeaks)),
        land.len(),
    )
}

fn paint_overview(map: &PlanetMap) -> image::RgbImage {
    let mut picture = image::RgbImage::new(map.columns as u32, map.rows as u32);
    for row in 0..map.rows {
        for column in 0..map.columns {
            let cell = map.at(column, row);
            picture.put_pixel(column as u32, row as u32, image::Rgb(overview_colour(cell)));
        }
    }
    picture
}

/// **The planet from above, before and after**: the overview of the small and
/// the Earth-sized planet of seed 1337 at a degree in two a cell, painted as
/// `engine::planet_repro::the_planet_from_above` paints it, and the shares of
/// the land the owner asked about printed under it.
///
/// ```text
/// PRIMITIVE_PROBE_DIR=<dir> PRIMITIVE_PROBE_TAG=after \
///   cargo test --release -p primitive_shared --lib -- --ignored --nocapture probe_the_planet_from_above
/// ```
#[test]
#[ignore = "a picture: run it in release"]
fn probe_the_planet_from_above() {
    for size in [PlanetSize::Small, PlanetSize::Earth] {
        let gen = planet(1337, size);
        let map = gen.planet_overview(720, 360).expect("a planet");
        let (dry, green, cold, mountain, land) = land_shares(&map);
        println!(
            "{size:?}: of {land} land cells dry {:.0}%, green {:.0}%, cold {:.0}%, mountain {:.0}%",
            dry * 100.0,
            green * 100.0,
            cold * 100.0,
            mountain * 100.0
        );
        for (from, to) in [(0.0f32, 12.0f32), (12.0, 35.0), (35.0, 55.0), (55.0, 70.0), (70.0, 90.0)] {
            let mut count = std::collections::BTreeMap::<String, usize>::new();
            let mut all = 0;
            for cell in map.cells.iter().filter(|c| c.land && c.latitude.abs() >= from && c.latitude.abs() < to) {
                *count.entry(format!("{:?}", cell.biome)).or_default() += 1;
                all += 1;
            }
            let mut parts: Vec<_> = count.into_iter().collect();
            parts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
            let line: Vec<String> = parts.iter().take(6).map(|(b, n)| format!("{b} {}%", n * 100 / all.max(1))).collect();
            println!("  {from:>2}..{to:<2}: {all:>6} land  {}", line.join(", "));
        }
        let name = format!("overview-{}", format!("{size:?}").to_lowercase());
        let path = probe_out(&name);
        paint_overview(&map).save(&path).expect("write png");
        println!("[probe] {}", path.display());
    }
}

/// The height of a world column and the slope round it over sixteen blocks:
/// the larger of the rises across eight either way along x and along z, in
/// blocks a block.
fn slope16(gen: &WorldGen, gx: i32, gz: i32) -> f64 {
    let along = (gen.height_at(gx + 8, gz) - gen.height_at(gx - 8, gz)).abs();
    let across = (gen.height_at(gx, gz + 8) - gen.height_at(gx, gz - 8)).abs();
    f64::from(along.max(across)) / 16.0
}

/// The ground round a world column as a picture, `side` blocks a side at
/// `step` blocks a pixel: the height in colour -- water blue, lowland green,
/// upland brown, the heights grey and white -- under a light from the
/// north-west.
fn relief_picture(gen: &WorldGen, (cx, cz): (i32, i32), side: i32, step: i32) -> image::RgbImage {
    let n = (side / step) as usize;
    let mut heights = vec![0i32; (n + 1) * (n + 1)];
    let mut water = vec![false; (n + 1) * (n + 1)];
    for j in 0..=n {
        for i in 0..=n {
            let (gx, gz) = (cx - side / 2 + i as i32 * step, cz - side / 2 + j as i32 * step);
            let h = gen.height_at(gx, gz);
            heights[j * (n + 1) + i] = h;
            water[j * (n + 1) + i] = h < gen.water_level_at(gx, gz);
        }
    }
    let mut picture = image::RgbImage::new(n as u32, n as u32);
    for j in 0..n {
        for i in 0..n {
            let h = heights[j * (n + 1) + i];
            let dx = f64::from(heights[j * (n + 1) + i + 1] - h) / f64::from(step);
            let dz = f64::from(heights[(j + 1) * (n + 1) + i] - h) / f64::from(step);
            // A light from the north-west and above.
            let shade = (0.75 - 0.9 * (dx * 0.7 + dz * 0.7)).clamp(0.25, 1.25);
            let over = f64::from(h - SEA_LEVEL);
            let [r, g, b] = if water[j * (n + 1) + i] {
                [60.0, 100.0, 170.0]
            } else if over < 30.0 {
                let t = over / 30.0;
                [90.0 + 60.0 * t, 150.0 - 10.0 * t, 70.0]
            } else if over < 80.0 {
                let t = (over - 30.0) / 50.0;
                [150.0 - 20.0 * t, 140.0 - 30.0 * t, 70.0 + 30.0 * t]
            } else {
                let t = ((over - 80.0) / 80.0).min(1.0);
                [130.0 + 110.0 * t, 110.0 + 130.0 * t, 100.0 + 140.0 * t]
            };
            let c = |v: f64| (v * shade).clamp(0.0, 255.0) as u8;
            picture.put_pixel(i as u32, j as u32, image::Rgb([c(r), c(g), c(b)]));
        }
    }
    picture
}

/// **Rivers through the ranges and out to the sea, photographed**: on the
/// Earth-sized planet of seed 1337, the first place a river and the first a
/// great river cross where a range stands (`water_gap`), and the first three
/// mouths the walks of `a_planets_rivers_run_out_to_the_sea_on_every_size_of_planet`
/// reach, a rocky one first if there is one -- each a relief map
/// (`relief_picture`). The before is the same binary with
/// `PRIMITIVE_PLANET_RIVERS=0`; the places are found the same way in both,
/// off the rivers' lines and the ranges before any gap, which the switch does
/// not move -- or pinned with `PRIMITIVE_RIVER_SPOTS=<x>,<z>;...`, as the after
/// prints them.
///
/// ```text
/// PRIMITIVE_PROBE_DIR=<dir> PRIMITIVE_PROBE_TAG=after \
///   cargo test --release -p primitive_shared --lib -- --ignored --nocapture probe_rivers_through_ranges_and_out_to_sea
/// ```
#[test]
#[ignore = "a picture: run it in release"]
fn probe_rivers_through_ranges_and_out_to_sea() {
    use super::landforms_tests::{line_stepped, river_ends_where, End};
    let gen = planet(1337, PlanetSize::Earth);
    let lap = gen.lap().expect("a planet");
    let pinned: Option<Vec<(String, (i32, i32))>> = std::env::var("PRIMITIVE_RIVER_SPOTS").ok().map(|spots| {
        spots
            .split(';')
            .filter_map(|spot| {
                let (name, at) = spot.split_once('=')?;
                let (x, z) = at.split_once(',')?;
                Some((name.trim().to_string(), (x.trim().parse().ok()?, z.trim().parse().ok()?)))
            })
            .collect()
    });
    let spots = pinned.unwrap_or_else(|| {
        let walks = river_ends_where(&gen, 30.0, 2);
        let mut spots = Vec::new();
        // A gap: along each order's lines from where they were found, the
        // first place the line crosses a range standing a hundred over the
        // country before any gap -- on land, and across it: a run of such
        // ground two to ten steps long, not a line laid along a crest.
        for (want, name) in [(1usize, "gorge-river"), (0, "gap-great-river")] {
            let order = &gen.river_orders()[want];
            let high = |p: &(f64, f64)| {
                let (gx, gz) = (p.0.round() as i32, p.1.round() as i32);
                let highland = gen.highland(gx, gz);
                let country = gen.slow_field(gx, gz, super::scale::SLOW_RANGES);
                gen.land_before_rivers(gx, gz).0 > f64::from(SEA_LEVEL) + 3.0 && gen.ranges(lap, gx, gz, country, highland).height > 100.0
            };
            let found = walks.iter().filter(|(index, _, _)| *index == want).find_map(|(_, start, _)| {
                [1.0, -1.0].into_iter().find_map(|way| {
                    let line = line_stepped(&gen, order, *start, way, 4_000, 60.0);
                    let flags: Vec<bool> = line.iter().map(high).collect();
                    let mut i = 0;
                    while i < flags.len() {
                        let run = flags[i..].iter().take_while(|&&f| f).count();
                        if (2..=10).contains(&run) {
                            return Some(line[i + run / 2]);
                        }
                        i += run.max(1);
                    }
                    None
                })
            });
            if let Some(p) = found {
                spots.push((name.to_string(), gen.wrap_off_planet(p.0.round() as i32, p.1.round() as i32)));
            }
        }
        // Mouths, a rocky one first.
        let mut mouths: Vec<(bool, (i32, i32))> = walks
            .iter()
            .flat_map(|(_, _, ends)| ends.iter().filter(|(end, _)| *end == End::Sea).map(|(_, at)| (at.0.round() as i32, at.1.round() as i32)))
            .map(|(px, pz)| (gen.coast_at(px, pz).rock > 0.5, gen.wrap_off_planet(px, pz)))
            .collect();
        mouths.sort_by_key(|(rocky, _)| !rocky);
        for (k, (rocky, at)) in mouths.into_iter().take(3).enumerate() {
            spots.push((format!("mouth-{k}{}", if rocky { "-rocky" } else { "" }), at));
        }
        spots
    });
    println!(
        "[probe] PRIMITIVE_RIVER_SPOTS=\"{}\"",
        spots.iter().map(|(name, (x, z))| format!("{name}={x},{z}")).collect::<Vec<_>>().join(";")
    );
    for (name, at) in spots {
        let (side, step) = if name.starts_with("mouth") { (768, 1) } else { (2_048, 2) };
        let path = probe_out(&format!("rivers-{name}"));
        relief_picture(&gen, at, side, step).save(&path).expect("write png");
        println!("[probe] {}", path.display());
    }
}

/// **A map of the ground round a new player's landing, four kilometres a
/// side**: the height in colour -- water blue, lowland green, upland brown,
/// the heights grey and white -- under a light from the north-west, two
/// blocks a pixel. What a range, a valley and a plain look like from above
/// is a thing the eye judges and no number does.
///
/// ```text
/// PRIMITIVE_PROBE_DIR=<dir> PRIMITIVE_PROBE_TAG=after \
///   cargo test --release -p primitive_shared --lib -- --ignored --nocapture probe_a_relief_map
/// ```
#[test]
#[ignore = "a picture: run it in release"]
fn probe_a_relief_map() {
    // Round the landing, and round the nearest crest of a range to it.
    // `PRIMITIVE_PROBE_AT=<x>,<z>` pins the second place, so the before
    // (which has no ranges to find) is drawn where the after was.
    let crest = match std::env::var("PRIMITIVE_PROBE_AT").ok().and_then(|at| {
        let (x, z) = at.split_once(',')?;
        Some((x.trim().parse().ok()?, z.trim().parse().ok()?))
    }) {
        Some(at) => at,
        None => {
            let probe = planet(1337, PlanetSize::Earth);
            let (px, pz, _) = crests(&probe, 1)[0];
            probe.wrap_off_planet(px, pz)
        }
    };
    println!("[probe] the range country at {},{}", crest.0, crest.1);
    for (seed, size, (cx, cz)) in [(1337u32, PlanetSize::Earth, (0, 0)), (1337, PlanetSize::Earth, crest)] {
        let gen = planet(seed, size);
        let picture = relief_picture(&gen, (cx, cz), 4_096, 2);
        let path = probe_out(&format!("relief-{seed}-{cx}_{cz}"));
        picture.save(&path).expect("write png");
        println!("[probe] {}", path.display());
    }
}

/// How much of a planet's land, by latitude band, is ground a field or a
/// house is laid on: a column whose rise over sixteen blocks either way is
/// under four. Sampled on a coarse grid of world columns round each band's
/// own meridian, the sea and the ice left out.
fn flat_share_by_belt(gen: &WorldGen, samples: i32) -> Vec<(f64, f64, usize)> {
    let lap = gen.circumference().expect("a planet");
    [10.0f64, 25.0, 45.0, 60.0]
        .iter()
        .map(|&degrees| {
            let (mut land, mut flat) = (0usize, 0usize);
            let (_, gz0) = gen.world_column_at(degrees, 0.0).expect("a planet");
            for k in 0..samples {
                // Spread round the whole lap and a few kilometres either side
                // of the parallel, so a band is many countries.
                let gx = ((i64::from(k) * 7_919 * 131) % i64::from(lap)) as i32;
                let gz = gz0 + (k * 3_571) % 6_000 - 3_000;
                let h = gen.height_at(gx, gz);
                if h <= SEA_LEVEL || gen.biome_at(gx, gz) == Biome::IceSheet {
                    continue;
                }
                land += 1;
                flat += usize::from(slope16(gen, gx, gz) < 0.25);
            }
            (degrees, flat as f64 / land.max(1) as f64, land)
        })
        .collect()
}

/// **What the planet's ground costs a chunk**: a square of 144 chunks round
/// the landing and 144 round the nearest crest of a range, each generated
/// cold on a thread of its own, three rounds. The switch between this
/// module's ground and the one before it is read once a process
/// (`ranges::reworked`), so the before is a second run with
/// `PRIMITIVE_PLANET_RELIEF=0`; run them in turn, twice, and read the least.
///
/// ```text
/// cargo test -p primitive_shared --lib -- --ignored --nocapture what_the_planet_ground_costs_a_chunk
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_the_planet_ground_costs_a_chunk() {
    use std::time::Instant;
    // The crest `probe_a_relief_map` found round seed 1337's landing.
    let crest = std::env::var("PRIMITIVE_PROBE_AT")
        .ok()
        .and_then(|at| {
            let (x, z) = at.split_once(',')?;
            Some((x.trim().parse::<i32>().ok()?, z.trim().parse::<i32>().ok()?))
        })
        .unwrap_or((-8_924, -6_586));
    let squares = [(0, 0), (crest.0.div_euclid(16) - 6, crest.1.div_euclid(16) - 6)];
    let mut least = [f64::MAX; 2];
    for _round in 0..3 {
        for (which, &(cx, cz)) in squares.iter().enumerate() {
            let took = std::thread::spawn(move || {
                let gen = planet(1337, PlanetSize::Earth);
                let clock = Instant::now();
                for dz in 0..12 {
                    for dx in 0..12 {
                        std::hint::black_box(gen.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
                    }
                }
                clock.elapsed().as_secs_f64()
            })
            .join()
            .expect("a timing thread");
            least[which] = least[which].min(took);
        }
    }
    println!(
        "relief {}: {:.2} ms a chunk round the landing, {:.2} ms round a range",
        if super::ranges::reworked() { "now" } else { "before" },
        least[0] * 1_000.0 / 144.0,
        least[1] * 1_000.0 / 144.0
    );
}

/// The flat share, printed. See `flat_share_by_belt`.
#[test]
#[ignore = "a measurement: run it in release"]
fn probe_the_flat_share() {
    for seed in [1337u32, 7, 4242] {
        for size in [PlanetSize::Earth, PlanetSize::Small] {
            let gen = planet(seed, size);
            for (degrees, flat, land) in flat_share_by_belt(&gen, 4_000) {
                println!("seed {seed} {size:?} at {degrees} degrees: {:.0}% of {land} land columns flat", flat * 100.0);
            }
        }
    }
}

/// **The lowland is mostly ground a field is laid on**: at every latitude
/// with country to farm, two thirds of the land and more is ground whose
/// rise over sixteen blocks either way is under four. The old ground of the
/// Earth-sized planet fails it (55 and 60 per cent at ten and at forty-five
/// degrees, measured with `PRIMITIVE_PLANET_RELIEF=0`); this one holds 72 to
/// 79 at every belt of both sizes.
#[test]
fn most_of_the_land_is_ground_a_field_can_be_laid_on() {
    for (seed, size) in [(1337u32, PlanetSize::Earth), (7, PlanetSize::Small)] {
        let gen = planet(seed, size);
        for (degrees, flat, land) in flat_share_by_belt(&gen, 900) {
            println!("seed {seed} {size:?} at {degrees} degrees: {:.0}% of {land} land columns flat", flat * 100.0);
            assert!(land >= 30, "{size:?} at {degrees}: only {land} land columns to judge by");
            assert!(flat > 0.65, "{size:?} at {degrees}: only {:.0}% of the land is flat enough to farm", flat * 100.0);
        }
    }
}

/// Crests of the ranges round a planet's landing: columns on the massif of
/// a range near its summit, and the strike of the system they are on.
fn crests(gen: &WorldGen, wanted: usize) -> Vec<(i32, i32, f64)> {
    let lap = gen.lap().expect("a planet");
    let (ox, oz) = gen.planet_origin();
    let mut found = Vec::new();
    for k in 0..40_000 {
        let (gx, gz) = (ox + (k % 200) * 97 - 9_700, oz + (k / 200) * 89 - 8_900);
        let highland = gen.highland(gx, gz);
        let relief = gen.ranges(lap, gx, gz, gen.slow_field(gx, gz, super::scale::SLOW_RANGES), highland);
        // On one system's crest, where the other is not standing too: a knot
        // of two ranges falls away every way.
        if relief.massif > 0.85 && gen.slow_field(gx, gz, super::scale::SLOW_RANGES).abs() > 0.3 {
            found.push((gx, gz, gen.range_strike_at(lap, gx, gz)));
            if found.len() == wanted {
                break;
            }
        }
    }
    found
}

/// **A range is a chain, not a knoll**: from a column on a range's crest,
/// the ground three hundred blocks along the range's strike either way is
/// still high ground, and three hundred across it has fallen most of the way
/// to the foot. The crease field this replaced had no strike -- its knolls
/// fell away the same in every direction.
#[test]
fn a_range_runs_along_its_strike_and_falls_away_across_it() {
    let gen = planet(1337, PlanetSize::Earth);
    let summits = crests(&gen, 40);
    assert!(summits.len() >= 20, "only {} crest columns in four hundred square kilometres round the landing", summits.len());
    let (mut along, mut across) = (0.0, 0.0);
    for &(gx, gz, strike) in &summits {
        let here = f64::from(gen.height_on_planet(gx, gz));
        // The strike is the direction the crest runs; across it is the
        // wave's own direction (`ranges::range_system`).
        let (sa, ca) = strike.sin_cos();
        let at = |dx: f64, dz: f64| f64::from(gen.height_on_planet(gx + dx.round() as i32, gz + dz.round() as i32));
        for d in [-300.0, 300.0] {
            along += here - at(ca * d, -sa * d);
            across += here - at(sa * d, ca * d);
        }
    }
    let n = (summits.len() * 2) as f64;
    println!("from {} crests: {:.1} blocks down along the strike, {:.1} across it", summits.len(), along / n, across / n);
    assert!(across / n > 15.0, "a range's flank falls only {:.1} blocks in half a kilometre", across / n);
    assert!(across > 2.0 * along, "the ground falls as much along a range as across it: a knoll, not a chain");
}

/// **A range meets the plain without a wall**: walked straight across a
/// range from one plain to the next, no column of the foothills steps more
/// than a body climbs with a jump.
#[test]
fn a_range_meets_the_plain_without_a_wall() {
    let gen = planet(1337, PlanetSize::Earth);
    let (mut worst, mut walks) = (0, 0);
    for &(gx, gz, strike) in crests(&gen, 12).iter() {
        let (sa, ca) = strike.sin_cos();
        let line: Vec<i32> = (-1_100..=1_100)
            .map(|d| gen.height_on_planet(gx + (sa * f64::from(d)).round() as i32, gz + (ca * f64::from(d)).round() as i32))
            .collect();
        // The foot: the outer half kilometre of the walk on either side.
        for side in [&line[..500], &line[line.len() - 500..]] {
            worst = worst.max(side.windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap_or(0));
        }
        walks += 1;
    }
    println!("{walks} walks across a range: the worst step in the foothills {worst} blocks");
    assert!(walks >= 8, "too few ranges to walk across");
    // Five is every hillside's bound
    // (`a_hillside_is_a_stack_of_shelves_rather_than_a_flight_of_walls`).
    assert!(worst <= 5, "a step of {worst} blocks in a range's foothills: a wall where the range meets the plain");
}

/// **The continents are green from orbit**: of a whole planet's land, ice
/// aside, at most a fifth is desert or dead wood, and half or more is
/// forest, grassland or savanna. The dry belt and the lee of the ranges are
/// where the deserts are, as on the Earth -- not the whole middle of the map.
#[test]
fn the_continents_are_green_from_orbit() {
    for (seed, size) in [(1337u32, PlanetSize::Earth), (1337, PlanetSize::Small), (4242, PlanetSize::Medium)] {
        let map = planet(seed, size).planet_overview(180, 90).expect("a planet");
        let (dry, green, cold, mountain, land) = land_shares(&map);
        println!(
            "{size:?} {seed}: of {land} land cells dry {:.0}%, green {:.0}%, cold {:.0}%, mountain {:.0}%",
            dry * 100.0,
            green * 100.0,
            cold * 100.0,
            mountain * 100.0
        );
        assert!(dry <= 0.2, "{size:?}: {:.0}% of the land is desert from orbit", dry * 100.0);
        assert!(green >= 0.5, "{size:?}: only {:.0}% of the land is green from orbit", green * 100.0);
    }
}

/// The land of an overview south of the ice, as a mask, and the landmasses
/// in it -- four-connected, closed round the lap -- largest first.
fn landmasses(map: &PlanetMap) -> (Vec<bool>, Vec<usize>) {
    let (w, h) = (map.columns, map.rows);
    let land: Vec<bool> = (0..w * h)
        .map(|i| {
            let cell = &map.cells[i];
            cell.land && cell.latitude.abs() < 66.0 && cell.biome != Biome::IceSheet
        })
        .collect();
    let mut seen = vec![false; w * h];
    let mut sizes = Vec::new();
    for start in 0..w * h {
        if !land[start] || seen[start] {
            continue;
        }
        let (mut stack, mut size) = (vec![start], 0usize);
        seen[start] = true;
        while let Some(i) = stack.pop() {
            size += 1;
            let (c, r) = (i % w, i / w);
            let mut near = vec![r * w + (c + 1) % w, r * w + (c + w - 1) % w];
            if r > 0 {
                near.push(i - w);
            }
            if r + 1 < h {
                near.push(i + w);
            }
            for n in near {
                if land[n] && !seen[n] {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        sizes.push(size);
    }
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    (land, sizes)
}

/// The box-counting dimension of an overview's coastline: the cells of land
/// beside the sea, counted in boxes of two to sixteen cells, and the slope of
/// the count against the box's size.
fn coast_dimension(map: &PlanetMap, land: &[bool]) -> f64 {
    let (w, h) = (map.columns, map.rows);
    let coast = |c: usize, r: usize| {
        let i = r * w + c;
        land[i] && [(c + 1) % w + r * w, (c + w - 1) % w + r * w, i.saturating_sub(w), (i + w).min(w * h - 1)].iter().any(|&n| !land[n])
    };
    let points: Vec<(f64, f64)> = [2usize, 4, 8, 16]
        .iter()
        .map(|&s| {
            let mut boxes = 0usize;
            for br in (0..h).step_by(s) {
                for bc in (0..w).step_by(s) {
                    let any = (br..(br + s).min(h)).any(|r| (bc..(bc + s).min(w)).any(|c| coast(c, r)));
                    boxes += usize::from(any);
                }
            }
            ((1.0 / s as f64).ln(), (boxes.max(1) as f64).ln())
        })
        .collect();
    let n = points.len() as f64;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let num: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let den: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    num / den
}

/// **The land is a few continents, and their coasts are the Earth's kind of
/// rough** (`plates`): of the land south of the ice, the seven largest
/// landmasses hold four fifths or more -- the old basin field strewed a
/// sea with specks and a continent with lakes -- and the coastline's
/// box-counting dimension lies between smooth (one) and the ragged noise it
/// was, about where the Earth's coasts are measured: 1.2 to 1.3.
#[test]
fn the_land_is_a_few_continents_with_coasts_of_the_earths_roughness() {
    for (seed, size) in [(1337u32, PlanetSize::Earth), (7, PlanetSize::Earth), (1337, PlanetSize::Small)] {
        let map = planet(seed, size).planet_overview(360, 180).expect("a planet");
        let (land, sizes) = landmasses(&map);
        let total: usize = sizes.iter().sum();
        let largest: usize = sizes.iter().take(7).sum();
        let dimension = coast_dimension(&map, &land);
        let share = land.iter().filter(|&&l| l).count() as f64 / land.len() as f64;
        println!(
            "{size:?} {seed}: {} landmasses, the seven largest {:.0}% of the land; land {:.0}% of the map; coast dimension {dimension:.2}",
            sizes.len(),
            largest as f64 * 100.0 / total.max(1) as f64,
            share * 100.0
        );
        assert!(largest * 10 >= total * 8, "{size:?} {seed}: the land is strewn, not gathered into continents");
        assert!((1.05..=1.45).contains(&dimension), "{size:?} {seed}: a coast of dimension {dimension:.2}");
        assert!((0.15..=0.4).contains(&share), "{size:?} {seed}: {:.0}% of the planet is land", share * 100.0);
    }
}

/// **The ice ends where the land and the sea say, not on a parallel**: on a
/// whole planet's overview, the latitude the ice begins at differs from one
/// meridian to the next by degrees, and lies nearer the equator over land
/// than over the sea.
#[test]
fn the_ice_edge_follows_the_land_and_wanders_with_the_longitude() {
    for (seed, size) in [(1337u32, PlanetSize::Earth), (1337, PlanetSize::Small)] {
        let map = planet(seed, size).planet_overview(240, 240).expect("a planet");
        let (mut edges, mut land_edges, mut sea_edges) = (Vec::new(), Vec::new(), Vec::new());
        for column in 0..map.columns {
            // From the equator north, the first cell of ice with ice north
            // of it too.
            let first = (1..map.rows / 2)
                .rev()
                .find(|&row| map.at(column, row).biome == Biome::IceSheet && map.at(column, row - 1).biome == Biome::IceSheet);
            if let Some(row) = first {
                let cell = map.at(column, row);
                edges.push(f64::from(cell.latitude));
                if map.at(column, row + 1).land {
                    land_edges.push(f64::from(cell.latitude));
                } else {
                    sea_edges.push(f64::from(cell.latitude));
                }
            }
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
        let spread = (edges.iter().map(|e| (e - mean(&edges)).powi(2)).sum::<f64>() / edges.len().max(1) as f64).sqrt();
        println!(
            "{size:?}: the ice begins at {:.1} degrees on average, {spread:.1} either way; over land {:.1} ({}), over sea {:.1} ({})",
            mean(&edges),
            mean(&land_edges),
            land_edges.len(),
            mean(&sea_edges),
            sea_edges.len()
        );
        assert!(edges.len() * 10 >= map.columns * 9, "{size:?}: the ice does not ring the pole");
        assert!(spread > 1.5, "{size:?}: the ice begins within {spread:.1} degrees of one parallel all the way round");
        if land_edges.len() >= 10 && sea_edges.len() >= 10 {
            assert!(mean(&land_edges) < mean(&sea_edges) - 1.0, "{size:?}: the ice reaches no further over land than over the sea");
        }
    }
}

/// **No wall of ice runs east and west**: walked along a parallel where the
/// ice begins, the walk goes onto the ice and off it again and again -- a
/// lobed front, floes and leads, and not a straight edge.
#[test]
fn the_edge_of_the_ice_is_a_lobed_front_on_the_ground() {
    let gen = planet(1337, PlanetSize::Small);
    let lap = gen.lap().expect("a planet");
    let mut best = 0;
    for degrees in (60..80).map(f64::from) {
        let gz = ((degrees - f64::from(PLANET_ORIGIN_DEGREES)) * lap.blocks_per_degree()) as i32;
        let on: Vec<bool> = (0..4_000).map(|i| gen.polar_cap(i * 4, gz) > 0.5).collect();
        let iced = on.iter().filter(|&&b| b).count();
        if !(400..=3_600).contains(&iced) {
            continue;
        }
        best = best.max(on.windows(2).filter(|w| w[0] != w[1]).count());
    }
    println!("the most changes onto and off the ice along sixteen kilometres of one parallel: {best}");
    assert!(best >= 6, "the ice's edge crosses a parallel only {best} times in sixteen kilometres");
}

/// **Where to stand to photograph a range**, from the plain and from its
/// peak: the highest column within half a kilometre of a crest, and the
/// lowest dry, level column a kilometre or so out from it, with the yaw
/// and pitch from each to the other in the convention `PRIMITIVE_LOOK`
/// reads (yaw 0 along +x, 90 along +z; pitch up). Prints the origin to
/// write into a save's `origin.txt`, so the game's coordinates are these.
///
/// ```text
/// cargo test --release -p primitive_shared --lib -- --ignored --nocapture probe_where_to_photograph_a_range
/// ```
#[test]
#[ignore = "a probe: run it in release"]
fn probe_where_to_photograph_a_range() {
    let gen = planet(1337, PlanetSize::Earth);
    // The tallest summit within eight kilometres of the spawn that has warm,
    // green country at its foot: a range a player walks to, not one in the
    // tundra. (`PRIMITIVE_PROBE_AT=x,z` names a crest instead.)
    let (cx, cz) = std::env::var("PRIMITIVE_PROBE_AT")
        .ok()
        .and_then(|at| {
            let (x, z) = at.split_once(',')?;
            Some((x.trim().parse::<i32>().ok()?, z.trim().parse::<i32>().ok()?))
        })
        .unwrap_or_else(|| {
            let (sx, sz) = gen.spawn_column();
            let mut best = (sx, sz, i32::MIN);
            for dz in (-8_000..=8_000).step_by(96) {
                for dx in (-8_000..=8_000).step_by(96) {
                    let (x, z) = (sx + dx, sz + dz);
                    let h = gen.height_at(x, z);
                    if h <= best.2 || h < SEA_LEVEL + 120 {
                        continue;
                    }
                    let green = (0..8).any(|k| {
                        let a = f64::from(k) * std::f64::consts::TAU / 8.0;
                        let (fx, fz) = (x + (a.cos() * 320.0) as i32, z + (a.sin() * 320.0) as i32);
                        matches!(gen.biome_at(fx, fz), Biome::Forest | Biome::Plains | Biome::BirchForest | Biome::Steppe)
                    });
                    // Inland: no sea within a kilometre, so the range is a
                    // range and not a coast standing up out of the water.
                    let inland = (0..12).all(|k| {
                        let a = f64::from(k) * std::f64::consts::TAU / 12.0;
                        gen.height_at(x + (a.cos() * 1_000.0) as i32, z + (a.sin() * 1_000.0) as i32) > SEA_LEVEL + 3
                    });
                    if green && inland {
                        best = (x, z, h);
                    }
                }
            }
            (best.0, best.1)
        });
    let mut peak = (cx, cz, gen.height_at(cx, cz));
    for dz in (-512..=512).step_by(4) {
        for dx in (-512..=512).step_by(4) {
            let h = gen.height_at(cx + dx, cz + dz);
            if h > peak.2 {
                peak = (cx + dx, cz + dz, h);
            }
        }
    }
    // Inside the render distance of the highest preset (24 chunks, 384
    // blocks) or the peak is not even loaded: the low, open ground nearest
    // the foot of the massif.
    let mut plain: Option<(i32, i32, i32)> = None;
    for step in 0..72 {
        let angle = f64::from(step) * std::f64::consts::TAU / 72.0;
        for reach in (240..=340).step_by(10) {
            let (x, z) = (peak.0 + (angle.cos() * f64::from(reach)) as i32, peak.1 + (angle.sin() * f64::from(reach)) as i32);
            let h = gen.height_at(x, z);
            if h <= SEA_LEVEL + 2 || slope16(&gen, x, z) > 0.3 {
                continue;
            }
            if plain.is_none_or(|p| h < p.2) {
                plain = Some((x, z, h));
            }
        }
    }
    let plain = plain.expect("a plain round the range");
    let look = |from: (i32, i32, i32), to: (i32, i32, i32)| {
        let (dx, dz) = (f64::from(to.0 - from.0), f64::from(to.1 - from.1));
        let yaw = dz.atan2(dx).to_degrees();
        let pitch = f64::from(to.2 - from.2).atan2(dx.hypot(dz)).to_degrees();
        (yaw, pitch)
    };
    let origin = gen.origin();
    println!("CHUNK_SIZE_Y {CHUNK_SIZE_Y}");
    println!("origin.txt: {} {} {}", origin.planet_origin.0, origin.planet_origin.1, origin.origin_degrees);
    let (yaw, pitch) = look(plain, peak);
    println!("peak  {} {} y={}", peak.0, peak.1, peak.2);
    println!("plain {} {} y={}  look from the plain: \"{yaw:.0} {pitch:.0}\"", plain.0, plain.1, plain.2);
    let (yaw, pitch) = look(peak, plain);
    println!("look from the peak: \"{yaw:.0} {pitch:.0}\"");
    // The walk from the plain to the summit, a line every sixty-four blocks.
    let steps = 24;
    for i in 0..=steps {
        let t = f64::from(i) / f64::from(steps);
        let x = plain.0 + (f64::from(peak.0 - plain.0) * t) as i32;
        let z = plain.1 + (f64::from(peak.1 - plain.1) * t) as i32;
        println!("  {x:>6} {z:>6}  y={:>3}  slope {:.2}  {}", gen.height_at(x, z), slope16(&gen, x, z), gen.biome_at(x, z).name());
    }
}

