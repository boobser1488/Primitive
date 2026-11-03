//! The ice's country held to what the module note promises: troughs flatter
//! than folds, ice by latitude and height, fjords only where a glaciated range
//! meets the sea, every tarn a proved basin, moraines on the ice's edge, and
//! nothing of it in an older edition.

use super::super::{Edition, PlanetSize, Preset, WorldGen, Zone, SEA_LEVEL};
use super::*;

/// A small planet of the newest edition, cut nowhere: asked in the planet's
/// own blocks.
pub(crate) fn iced(seed: u32) -> WorldGen {
    WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(Edition::Catchments)
}

/// The rows of a small planet at a whole latitude, north or south.
fn row_at(gen: &WorldGen, degrees: f64) -> i32 {
    let lap = gen.lap().expect("a planet");
    let origin_degrees = gen.degrees_north(0);
    ((degrees - origin_degrees) * lap.blocks_per_degree()).round() as i32
}

/// Columns of glaciated range flank on a small planet: (x, z) where the ice
/// is thick and a range's massif is between its crest and its foot.
pub(crate) fn glaciated_flanks(gen: &WorldGen, most: usize) -> Vec<(i32, i32)> {
    let lap = gen.circumference().expect("a planet");
    let mut found = Vec::new();
    for degrees in [62.0, -62.0, 58.0, -58.0, 66.0, -66.0] {
        let z = row_at(gen, degrees);
        for x in (0..lap).step_by(97) {
            if gen.glaciation(x, z) < 0.9 {
                continue;
            }
            let highland = gen.highland(x, z);
            if gen.planet_ranges(x, z, highland, 1.0).is_some_and(|r| (0.35..0.6).contains(&r.massif) && r.height > 40.0)
                && gen.laid_land(x, z).0 > f64::from(SEA_LEVEL) + 30.0
            {
                found.push((x, z));
                if found.len() >= most {
                    return found;
                }
            }
        }
    }
    found
}

/// One profile along a range's strike through a column, `range_system`'s
/// height at every block, with the ice given.
fn along_strike(gen: &WorldGen, (x, z): (i32, i32), ice: f64, span: i32) -> Vec<f64> {
    let lap = gen.lap().expect("a planet");
    let angle = gen.range_strike_at(lap, x, z);
    // The system the column leans to, as `ranges` picks it: its own strike and
    // its own salt.
    let salt = if gen.slow_field(x, z, super::super::scale::SLOW_RANGES) >= 0.0 { 0.0 } else { 5_011.0 };
    // Along the strike is across the wave of the spurs: the crests run along
    // `angle`'s normal, so a walk along (cos, -sin) crosses the ravines.
    let (sin, cos) = angle.sin_cos();
    (-span..=span)
        .map(|s| {
            let (px, pz) = ((f64::from(x) + cos * f64::from(s)).round() as i32, (f64::from(z) - sin * f64::from(s)).round() as i32);
            // In blocks of a home range's crest, so a slope reads as one.
            gen.range_system(lap, px, pz, angle, salt, ice).height * 200.0
        })
        .collect()
}

/// A profile's slopes, gentlest first, in blocks a block, each read over
/// eight blocks so the rock's knolls do not count as walls.
fn slopes(profile: &[f64]) -> Vec<f64> {
    let mut slopes: Vec<f64> = profile.windows(9).map(|w| (w[8] - w[0]).abs() / 8.0).collect();
    slopes.sort_by(f64::total_cmp);
    slopes
}

/// The slope a share of a profile is gentler than.
fn percentile(sorted: &[f64], share: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * share) as usize]
}

#[test]
fn a_glaciated_ravine_is_a_trough_flatter_on_its_floor_and_steeper_in_its_walls_than_a_fold() {
    let gen = iced(1337);
    let flanks = glaciated_flanks(&gen, 12);
    assert!(flanks.len() >= 4, "a small planet with hardly a glaciated range: {}", flanks.len());
    // **A U is flat ground and walls, a V is slope**: the trough's steepest
    // tenth is steeper than the fold's, and steeper *for its gentlest third*
    // -- the walls stand over floors rather than over more slope. Read off the
    // slopes and not the heights, because a walk along the strike crosses the
    // range's own fall too, and a tilted floor is still a floor; and as a
    // ratio, because that fall is in the gentle third of both.
    let (mut u, mut ravines) = (0, 0);
    for &column in &flanks {
        // One spur spacing either side: a ravine and the spurs round it.
        let fold = slopes(&along_strike(&gen, column, 0.0, 420));
        let trough = slopes(&along_strike(&gen, column, 1.0, 420));
        if fold == trough {
            // No ravine on this walk: the flank's wave is nought here.
            continue;
        }
        ravines += 1;
        let ratio = |s: &[f64]| percentile(s, 0.9) / percentile(s, 0.33).max(1e-3);
        let flatter = ratio(&trough) > ratio(&fold);
        let steeper = percentile(&trough, 0.9) > percentile(&fold, 0.9) * 1.1;
        println!(
            "{column:?}: gentlest third {:.3} against {:.3}, steepest tenth {:.3} against {:.3}",
            percentile(&trough, 0.33),
            percentile(&fold, 0.33),
            percentile(&trough, 0.9),
            percentile(&fold, 0.9)
        );
        if flatter && steeper {
            u += 1;
        }
    }
    assert!(
        ravines >= 4 && u * 3 >= ravines * 2,
        "only {u} of {ravines} glaciated ravines came out flatter-floored and steeper-walled than their fold"
    );
}

#[test]
fn the_ice_lies_by_latitude_and_by_the_height_of_the_ranges() {
    let gen = iced(1337);
    let lap = gen.circumference().expect("a planet");
    let share = |degrees: f64, test: &dyn Fn(f64, f64) -> bool| {
        let z = row_at(&gen, degrees);
        let columns: Vec<_> = (0..lap).step_by(211).map(|x| (gen.glaciation(x, z), gen.highland(x, z))).collect();
        columns.iter().filter(|(ice, highland)| test(*ice, *highland)).count() as f64 / columns.len() as f64
    };
    // The tropics' lowland never; the far north's nearly always.
    assert_eq!(share(5.0, &|ice, highland| ice > 0.0 && highland < 0.5), 0.0, "ice on a tropical lowland");
    assert!(share(66.0, &|ice, _| ice > 0.9) > 0.9, "the lowland at sixty-six degrees was not under the sheet");
    assert!(share(-66.0, &|ice, _| ice > 0.9) > 0.9, "the south's sixty-six degrees was not under the sheet");
    // Between, the high ground before the low: at forty degrees whatever ice
    // there is stands on high ground.
    let z = row_at(&gen, 40.0);
    for x in (0..lap).step_by(131) {
        let ice = gen.glaciation(x, z);
        if ice > 0.5 {
            assert!(gen.highland(x, z) > 0.55, "ice at forty degrees on a lowland at {x},{z}");
        }
    }
}

#[test]
fn fjords_are_cut_only_at_high_latitude_on_mountainous_glaciated_coasts() {
    let gen = iced(1337);
    let lap = gen.circumference().expect("a planet");
    let mut cut = 0;
    for degrees in (30..=72).step_by(3).flat_map(|d| [f64::from(d), -f64::from(d)]) {
        let z = row_at(&gen, degrees);
        for x in (0..lap).step_by(23) {
            let coast = gen.coast_at(x, z);
            if !(0.0..FJORD_HEAD).contains(&coast.base) {
                continue;
            }
            let high = f64::from(SEA_LEVEL) + 30.0;
            if gen.fjord_ground(x, z, high) < high {
                cut += 1;
                // A fjord lets go over a cell of its fade's lattice
                // (`fjord_fade`): the country is asked of the corners of the
                // column's cell, one of which has to be a fjord's.
                let cell = FJORD_FADE_CELL;
                let (cx, cz) = (x.div_euclid(cell) * cell, z.div_euclid(cell) * cell);
                let corners = [(cx, cz), (cx + cell, cz), (cx, cz + cell), (cx + cell, cz + cell)];
                let fjord_country = |&(x, z): &(i32, i32)| {
                    gen.coast_at(x, z).rock > 0.2
                        && gen.degrees_north(z).abs() >= FJORD_LATITUDE
                        && gen.highland(x, z) > FJORD_HIGHLAND.0
                        && gen.glaciation(x, z) > 0.3
                };
                assert!(
                    corners.iter().any(fjord_country),
                    "a fjord at {x},{z} with no corner of its cell in a fjord's country: {degrees} degrees, rock {:.2}",
                    coast.rock
                );
            }
        }
    }
    assert!(cut > 0, "not one fjord on a small planet's cold coasts");
}

/// **No fin of rock stands in a fjord**: round the first dozen fjords of a
/// small planet's cold coasts, every column of the real ground standing more
/// than `STANDS` blocks out of the water, between two reaches of water the
/// fjords let in, has land under it at least `FIN` blocks across along every
/// one of four ways -- a ledge of talus or a skerry four blocks over the water
/// is the wall's foot or what a remnant was cut down to, not a fin. Two cuts
/// that ran close once left a sliver a block or two thick between them, tens
/// of blocks tall, and where the field turned between two lines it left a
/// needle standing on the floor -- the "обрубки" of the first ground picture.
#[test]
fn no_fin_of_rock_stands_in_a_fjord() {
    const FIN: i32 = 6;
    const STANDS: i32 = 4;
    const SIDE: i32 = 72;
    let gen = iced(1337);
    let lap = gen.circumference().expect("a planet");
    let high = f64::from(SEA_LEVEL) + 200.0;
    let mut sites = Vec::new();
    'rows: for degrees in (54..=72).step_by(2).flat_map(|d| [f64::from(d), -f64::from(d)]) {
        let z = row_at(&gen, degrees);
        let mut last: Option<i32> = None;
        for x in (0..lap).step_by(29) {
            if last.is_none_or(|l| x - l > 400) && gen.fjord_ground(x, z, high) < f64::from(SEA_LEVEL) {
                sites.push((x, z));
                last = Some(x);
                if sites.len() >= 12 {
                    break 'rows;
                }
            }
        }
    }
    assert!(sites.len() >= 4, "only {} fjords to look at", sites.len());
    let mut fins = Vec::new();
    let mut standing = 0;
    for &(cx, cz) in &sites {
        let (x0, z0) = (cx - SIDE / 2, cz - SIDE / 2);
        let heights: Vec<i32> = (0..SIDE * SIDE).map(|k| gen.height_on_planet((x0 + k % SIDE).rem_euclid(lap), z0 + k / SIDE)).collect();
        let at = |i: i32, j: i32| ((0..SIDE).contains(&i) && (0..SIDE).contains(&j)).then(|| heights[(j * SIDE + i) as usize]);
        for j in 0..SIDE {
            for i in 0..SIDE {
                let Some(h) = at(i, j) else { continue };
                if h <= SEA_LEVEL + STANDS || gen.fjord_ground((x0 + i).rem_euclid(lap), z0 + j, high) >= high {
                    continue;
                }
                standing += 1;
                // Across land along a way, both directions, to the water at
                // each end -- and a remnant only where both are a fjord's
                // water. The tip of a headland between a fjord and the open
                // sea, or a river's mouth, narrows to a point as every
                // headland does; the window's edge counts as land going on.
                let across = |dx: i32, dz: i32| {
                    let mut run = 1;
                    for sign in [1, -1] {
                        let mut k = 1;
                        loop {
                            let (a, b) = (i + sign * dx * k, j + sign * dz * k);
                            match at(a, b) {
                                None => return i32::MAX,
                                Some(h) if h > SEA_LEVEL => run += 1,
                                Some(_) => {
                                    if gen.fjord_ground((x0 + a).rem_euclid(lap), z0 + b, high) >= f64::from(SEA_LEVEL) {
                                        return i32::MAX;
                                    }
                                    break;
                                }
                            }
                            k += 1;
                        }
                    }
                    run
                };
                let narrowest = [(1, 0), (0, 1), (1, 1), (1, -1)].iter().map(|&(dx, dz)| across(dx, dz)).min().unwrap();
                if narrowest < FIN {
                    fins.push(format!("{},{} stands {} over the sea, {narrowest} across", x0 + i, z0 + j, h - SEA_LEVEL));
                }
            }
        }
    }
    println!("{} fjords, {standing} columns standing in their reach, {} fins", sites.len(), fins.len());
    assert!(standing > 100, "only {standing} columns of rock round the fjords");
    assert!(fins.is_empty(), "{} fins of rock in the fjords, the first: {:?}", fins.len(), &fins[..fins.len().min(8)]);
}

#[test]
fn every_tarn_is_a_proved_basin() {
    let gen = iced(1337);
    let flanks = glaciated_flanks(&gen, 40);
    let mut tarns = 0;
    let mut cirques = 0;
    let mut seen = std::collections::HashSet::new();
    for &(x, z) in &flanks {
        for dz in -3..=3 {
            for dx in -3..=3 {
                let (cell_x, cell_z) = (x.div_euclid(CIRQUE_CELL) + dx, z.div_euclid(CIRQUE_CELL) + dz);
                if !seen.insert((cell_x, cell_z)) || gen.cirque_site(cell_x, cell_z).is_none() {
                    continue;
                }
                cirques += 1;
                let (cx, cz) = gen.cirque_candidate(cell_x, cell_z);
                let pond = super::super::scale::EARTH_POND_CELL;
                let Some(lake) = gen.lake_site(cx.div_euclid(pond), cz.div_euclid(pond)) else {
                    continue;
                };
                if (lake.centre_x, lake.centre_z) != (cx, cz) {
                    continue;
                }
                tarns += 1;
                // The proof, read back off the ground as it came out: every
                // column of the bed under the water, every column of the ring
                // round the furthest the shore reaches at or over it.
                let edge = lake.radius + gen.pond_wobble(lake.radius).ceil() as i32 + 1;
                for oz in -edge..=edge {
                    for ox in -edge..=edge {
                        let d2 = ox * ox + oz * oz;
                        let (px, pz) = (cx + ox, cz + oz);
                        if d2 <= gen.lake_reach2(&lake, px, pz) {
                            assert!(gen.height_on_planet(px, pz) < lake.water, "a tarn's bed at {px},{pz} is not under its water");
                        } else if d2 <= edge * edge {
                            assert!(gen.height_on_planet(px, pz) >= lake.water, "a tarn's rim at {px},{pz} is under its water: it would pour out");
                        }
                    }
                }
                assert!(lake.water > SEA_LEVEL + 30, "a tarn down at {} -- a cirque is high country", lake.water);
            }
        }
    }
    assert!(cirques > 0, "not one cirque round {} glaciated flanks", flanks.len());
    assert!(tarns > 0, "{cirques} cirques and not one tarn");
}

#[test]
fn a_moraine_stands_only_along_the_edge_of_the_ice() {
    let gen = iced(1337);
    let lap = gen.circumference().expect("a planet");
    let mut ridges = 0;
    for degrees in [44.0, 47.0, 50.0, 53.0, 56.0, 59.0, -50.0, -53.0, -56.0] {
        let z = row_at(&gen, degrees);
        for x in (0..lap).step_by(7) {
            let moraine = gen.moraine(x, z);
            if moraine > 0.0 {
                ridges += 1;
                let ice = gen.glaciation(x, z);
                assert!(
                    MORAINE_BAND.0 < ice && ice < MORAINE_BAND.1,
                    "a moraine at {x},{z} where the ice field is {ice:.2}, far from its edge"
                );
                assert!(moraine <= 4.0, "a moraine of {moraine:.1} blocks: a dyke, not a ridge");
            }
        }
    }
    assert!(ridges > 0, "no moraine anywhere across the ice's edge");
}

#[test]
fn an_older_edition_has_no_ice_age() {
    let gen = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small);
    let lap = gen.circumference().expect("a planet");
    for degrees in [10.0, 50.0, 62.0, -66.0] {
        let z = row_at(&gen, degrees);
        for x in (0..lap).step_by(1_009) {
            assert_eq!(gen.glaciation(x, z), 0.0);
            assert_eq!(gen.moraine(x, z), 0.0);
            assert!(gen.volcano_near(x, z).is_none());
        }
    }
}

#[test]
fn the_ice_and_the_volcanoes_are_the_same_whichever_thread_comes_from_whichever_side() {
    // The sites are remembered per thread; two threads walking the same
    // columns in opposite orders, across the seams of the cells and of the
    // lap, must draw the same ground.
    let gen = iced(1337);
    let lap = gen.circumference().expect("a planet");
    let mut columns: Vec<(i32, i32)> = glaciated_flanks(&gen, 6);
    for &(x, z) in &columns.clone() {
        let (sx, sz) = (x.div_euclid(CIRQUE_CELL) * CIRQUE_CELL, z.div_euclid(CIRQUE_CELL) * CIRQUE_CELL);
        columns.extend((-3..3).map(|d| (sx + d, sz + 40)));
    }
    let cell = gen.volcano_cell();
    columns.extend((-3..3).flat_map(|d| [(d, row_at(&gen, 20.0)), (lap + d, row_at(&gen, 20.0)), (cell + d, row_at(&gen, -15.0))]));
    let walk = |order: Vec<(i32, i32)>| {
        let gen = gen.clone();
        std::thread::spawn(move || order.iter().map(|&(x, z)| ((x, z), gen.height_on_planet(x, z))).collect::<std::collections::HashMap<_, _>>())
            .join()
            .expect("a walk")
    };
    let forward = walk(columns.clone());
    let back = walk(columns.iter().rev().copied().collect());
    assert_eq!(forward, back);
    for d in -3..3 {
        let z = row_at(&gen, 20.0);
        assert_eq!(forward[&(d, z)], forward[&(lap + d, z)], "the ground is two things either side of the date line at {d}");
    }
}

/// Where the pictures go: `PRIMITIVE_MAP_DIR`, or `target/worldgen_icefire`.
pub(crate) fn map_dir() -> std::path::PathBuf {
    let dir = std::env::var_os("PRIMITIVE_MAP_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/worldgen_icefire"));
    std::fs::create_dir_all(&dir).expect("a folder for the maps");
    dir
}

/// A map of the ground around a column: the sea by depth, lakes pale, rivers
/// bright, the land by height with hill shading, moraine gravel tan, the
/// volcanic rock dark and the snow white over its line.
pub(crate) fn draw_map(gen: &WorldGen, name: &str, (cx, cz): (i32, i32), side: u32, scale: i32) {
    let half = side as i32 / 2;
    let mut heights = vec![0i32; (side * side) as usize];
    for j in 0..side as i32 {
        for i in 0..side as i32 {
            heights[(j * side as i32 + i) as usize] = gen.height_on_planet(cx + (i - half) * scale, cz + (j - half) * scale);
        }
    }
    let mut pixels = Vec::with_capacity((side * side * 3) as usize);
    for j in 0..side as i32 {
        for i in 0..side as i32 {
            let (px, pz) = (cx + (i - half) * scale, cz + (j - half) * scale);
            let h = heights[(j * side as i32 + i) as usize];
            let water = gen.water_level_at(px, pz);
            let colour: [u8; 3] = if h < water {
                if water > SEA_LEVEL {
                    [110, 200, 240]
                } else {
                    let depth = (SEA_LEVEL - h).clamp(0, 40) as f32 / 40.0;
                    [(20.0 * (1.0 - depth)) as u8 + 10, (90.0 * (1.0 - depth)) as u8 + 25, (170.0 - 70.0 * depth) as u8]
                }
            } else {
                let west = heights[(j * side as i32 + (i - 1).max(0)) as usize];
                let north = heights[((j - 1).max(0) * side as i32 + i) as usize];
                let shade = (1.0 + 0.12 * f64::from((h - west) + (h - north)) / f64::from(scale)).clamp(0.55, 1.45);
                let rise = (h - SEA_LEVEL).clamp(0, 260) as f64 / 260.0;
                let mut c = [70.0 + 130.0 * rise, 140.0 + 40.0 * rise - 60.0 * rise * rise, 60.0 + 120.0 * rise];
                if gen.volcanic_rock(px, pz).is_some() {
                    c = [70.0 + 60.0 * rise, 55.0 + 50.0 * rise, 60.0 + 50.0 * rise];
                }
                if gen.moraine(px, pz) > 0.8 {
                    c = [200.0, 180.0, 120.0];
                }
                let biome = gen.biome_from(px, pz, h);
                if matches!(biome, super::super::Biome::SnowyPeaks | super::super::Biome::IceSheet) {
                    c = [235.0, 240.0, 245.0];
                }
                [(c[0] * shade).min(255.0) as u8, (c[1] * shade).min(255.0) as u8, (c[2] * shade).min(255.0) as u8]
            };
            pixels.extend(colour);
        }
    }
    let path = map_dir().join(name);
    image::RgbImage::from_raw(side, side, pixels).expect("a map").save(&path).expect("the map written");
    println!("wrote {}", path.display());
}

/// A plot of height profiles, one colour a line, written as a PNG: the
/// cross-sections the U and the V are judged by.
pub(crate) fn draw_profiles(name: &str, profiles: &[(&str, [u8; 3], Vec<f64>)]) {
    let (w, h) = (900u32, 420u32);
    let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([250, 250, 250]));
    let (low, high) = profiles.iter().flat_map(|p| p.2.iter()).fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let span = (high - low).max(1.0);
    // The sea's level as a grey line where it is in range.
    let sea = f64::from(SEA_LEVEL);
    if (low..=high).contains(&sea) {
        let y = (f64::from(h - 20) - (sea - low) / span * f64::from(h - 40)) as u32;
        for x in 0..w {
            img.put_pixel(x, y, image::Rgb([150, 170, 200]));
        }
    }
    for (_, colour, values) in profiles {
        let n = values.len().max(2);
        let mut last: Option<(i64, i64)> = None;
        for (k, &v) in values.iter().enumerate() {
            let x = (k as f64 / (n - 1) as f64 * f64::from(w - 1)) as i64;
            let y = (f64::from(h - 20) - (v - low) / span * f64::from(h - 40)) as i64;
            if let Some((lx, ly)) = last {
                let steps = (x - lx).abs().max((y - ly).abs()).max(1);
                for s in 0..=steps {
                    let (px, py) = (lx + (x - lx) * s / steps, ly + (y - ly) * s / steps);
                    for t in 0..2 {
                        if (0..i64::from(w)).contains(&px) && (0..i64::from(h)).contains(&(py + t)) {
                            img.put_pixel(px as u32, (py + t) as u32, image::Rgb(*colour));
                        }
                    }
                }
            }
            last = Some((x, y));
        }
    }
    let path = map_dir().join(name);
    img.save(&path).expect("the plot written");
    println!("wrote {} ({})", path.display(), profiles.iter().map(|p| p.0).collect::<Vec<_>>().join(", "));
}

/// Prints where the ice's landforms are on a small planet, for the pictures.
#[test]
#[ignore = "a probe: prints places to look at"]
fn probe_the_ice() {
    let gen = iced(1337);
    let origin = gen.origin().planet_origin;
    println!("origin {origin:?}");
    for (x, z) in glaciated_flanks(&gen, 8) {
        println!("glaciated flank {x},{z} ice {:.2} highland {:.2}", gen.glaciation(x, z), gen.highland(x, z));
    }
    let lap = gen.circumference().unwrap();
    let mut shown = 0;
    for degrees in (52..=72).step_by(2).flat_map(|d| [f64::from(d), -f64::from(d)]) {
        let z = row_at(&gen, degrees);
        for x in (0..lap).step_by(31) {
            let coast = gen.coast_at(x, z);
            if !(2.0..8.0).contains(&coast.base) {
                continue;
            }
            let high = f64::from(SEA_LEVEL) + 30.0;
            if gen.fjord_ground(x, z, high) < f64::from(SEA_LEVEL) && shown < 12 {
                shown += 1;
                println!("fjord at {x},{z} ({degrees} deg), coast {:.0} in, height {}", coast.distance, gen.height_on_planet(x, z));
            }
        }
    }
}

/// **The pictures**: a fjord coast, a glaciated range with its troughs and
/// cirques, the lake country and the moraines, each as a map; and the
/// cross-section of a ravine with the ice and without. `PRIMITIVE_ICE_FIRE=0`
/// draws the same places as they were, with `_before` in the names.
#[test]
#[ignore = "a picture: writes PNGs to target/worldgen_icefire"]
fn draw_the_ice() {
    let gen = iced(1337);
    let tag = if ice_and_fire() { "after" } else { "before" };
    let at = |name: &str| -> Option<(i32, i32)> {
        let v = std::env::var(name).ok()?;
        let (a, b) = v.split_once(',')?;
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
    };
    // The flank whose ravines the ice changed most, for the cross-section
    // through the real ground: printed, so a "before" run is told it.
    let flanks = glaciated_flanks(&gen, 40);
    let most = flanks.iter().copied().max_by(|&a, &b| {
        let change = |c| along_strike(&gen, c, 0.0, 420).iter().zip(along_strike(&gen, c, 1.0, 420)).map(|(f, t)| (f - t).abs()).sum::<f64>();
        change(a).total_cmp(&change(b))
    });
    println!("the most changed flank: {most:?}");
    let range = at("ICE_RANGE").or(most).expect("a glaciated range");
    draw_map(&gen, &format!("range_{tag}.png"), range, 512, 4);
    draw_map(&gen, &format!("range_detail_{tag}.png"), range, 512, 1);
    if let Some(fjord) = at("ICE_FJORD") {
        draw_map(&gen, &format!("fjord_{tag}.png"), fjord, 512, 6);
        draw_map(&gen, &format!("fjord_detail_{tag}.png"), fjord, 512, 2);
    }
    if let Some(plain) = at("ICE_PLAIN") {
        draw_map(&gen, &format!("lake_country_{tag}.png"), plain, 512, 4);
    }
    // The cross-section: one ravine in the real ground, with and without.
    let lap = gen.lap().unwrap();
    let (x, z) = range;
    let angle = gen.range_strike_at(lap, x, z);
    let (sin, cos) = angle.sin_cos();
    let real: Vec<f64> = (-420..=420)
        .map(|s| f64::from(gen.height_on_planet((f64::from(x) + cos * f64::from(s)).round() as i32, (f64::from(z) - sin * f64::from(s)).round() as i32)))
        .collect();
    draw_profiles(&format!("trough_ground_{tag}.png"), &[("ground", [30, 60, 160], real)]);
    draw_profiles(
        "trough_vs_fold.png",
        &[("fold (no ice)", [200, 60, 40], along_strike(&gen, range, 0.0, 420)), ("trough (ice)", [30, 60, 160], along_strike(&gen, range, 1.0, 420))],
    );
}
