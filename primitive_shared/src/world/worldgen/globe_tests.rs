//! The `Globe` edition (`planet`, "The globe"; `docs/world/sphere_plan.md`,
//! step 2a): rows that are rings of their parallels, the slow fields read on
//! the ball, and every older edition drawn to the block as it was.
//!
//! The maps of a globe beside the cylinder it was are `globe_maps_of_one_seed`
//! (ignored, run by hand): `target/globe/step2c/`.

use super::planet::BALL_GAIN;
use super::scale::{SLOW_BASIN, SLOW_HIGHLAND, SLOW_RAIN, SLOW_SAND, SLOW_WEATHER};
use super::*;

fn planet(seed: u32, edition: Edition) -> WorldGen {
    WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(edition)
}

/// A small deterministic stream of numbers in 0 .. 1, so a sample is the
/// same sample every run and on every machine.
struct Stream(u64);

impl Stream {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

fn spread(values: &[f64]) -> f64 {
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64).sqrt()
}

/// **The gain is what it says it is**: the plane's two-dimensional Perlin
/// noise over the three-dimensional noise read on the surface of a ball,
/// standard deviation over standard deviation, a few hundred thousand
/// samples of each. If the noise crate's scaling ever moved, every
/// threshold on a globe would move with it, and this says so first.
#[test]
fn the_balls_gain_is_the_ratio_of_the_two_spreads() {
    use noise::core::perlin::{perlin_2d, perlin_3d};
    let table = noise::permutationtable::PermutationTable::new(1337);
    let mut stream = Stream(7);
    let (mut plane, mut ball) = (Vec::new(), Vec::new());
    for _ in 0..300_000 {
        plane.push(perlin_2d([stream.next() * 256.0, stream.next() * 256.0], &table));
        // A point of a sphere a thousand cells round, as the slow fields
        // read it: uniform over its surface.
        let (z, angle) = (2.0 * stream.next() - 1.0, stream.next() * std::f64::consts::TAU);
        let r = (1.0 - z * z).sqrt() * 160.0;
        ball.push(perlin_3d([r * angle.cos() + 0.37, r * angle.sin() - 0.37, z * 160.0 + 0.18], &table));
    }
    let ratio = spread(&plane) / spread(&ball);
    println!("plane {:.4}, ball {:.4}, ratio {ratio:.4}", spread(&plane), spread(&ball));
    assert!((ratio - BALL_GAIN).abs() < 0.01, "the plane's spread over the ball's is {ratio:.4}, the gain {BALL_GAIN}");
}

/// The thresholds the slow fields are cut at, as `(field, name, threshold,
/// above)`: the basin's zero is the coast of the continents, the highland's
/// two the foothills and the ranges where the sand stops, the rain's two
/// the sand sea's ramp (`SAND_SEA`), and the sand's two the desert line and
/// the bare dunes (`SAND_DESERT`, `SAND_BARE`).
const CUTS: [(usize, &str, f64, bool); 9] = [
    (SLOW_BASIN, "basin > 0 (land)", 0.0, true),
    (SLOW_HIGHLAND, "highland > 0.5", 0.5, true),
    (SLOW_HIGHLAND, "highland > 0.62", 0.62, true),
    (SLOW_WEATHER, "weather < 0", 0.0, false),
    (SLOW_RAIN, "rain < -0.34 (SAND_SEA.0)", -0.34, false),
    (SLOW_RAIN, "rain < 0", 0.0, false),
    (SLOW_RAIN, "rain > 0.35", 0.35, true),
    (SLOW_SAND, "sand > 0.05 (SAND_DESERT)", 0.05, true),
    (SLOW_SAND, "sand > 0.35 (SAND_BARE)", 0.35, true),
];

/// The share of samples past each of `CUTS`, at `samples` points uniform in
/// longitude and in latitude over the inhabited bands: the same latitudes
/// for both editions, so what differs is how the fields are read.
fn shares(gen: &WorldGen, seed: u32, samples: usize) -> [f64; CUTS.len()] {
    let lap = gen.lap().expect("a planet");
    let mut stream = Stream(u64::from(seed) * 7_919 + 1);
    let mut past = [0usize; CUTS.len()];
    for _ in 0..samples {
        let latitude = -70.0 + 140.0 * stream.next();
        let longitude = -180.0 + 360.0 * stream.next();
        let (px, pz) = gen.column_at(lap, latitude, longitude);
        let fields = gen.slow_exact(px, pz);
        for (count, &(field, _, threshold, above)) in past.iter_mut().zip(CUTS.iter()) {
            if (fields[field] > threshold) == above {
                *count += 1;
            }
        }
    }
    past.map(|count| count as f64 / samples as f64)
}

/// **A slow field read on the ball falls past every threshold at the share
/// the plane's did**, over ten seeds: the basin's zero, the highland's two,
/// the rain where the sand seas begin, the desert line and the bare dunes.
/// Every one of those numbers was tuned on the plane's field, over years;
/// a globe that drew them at another share would be another planet in
/// every province, not the same planet the right shape.
#[test]
fn the_sphere_read_slow_fields_keep_the_planes_distribution() {
    const SEEDS: u32 = 10;
    const SAMPLES: usize = 1_500;
    let (mut cylinder, mut ball) = ([0.0; CUTS.len()], [0.0; CUTS.len()]);
    for seed in 1..=SEEDS {
        for (sum, edition) in [(&mut cylinder, Edition::Catchments), (&mut ball, Edition::Globe)] {
            let gen = planet(seed, edition);
            for (s, share) in sum.iter_mut().zip(shares(&gen, seed, SAMPLES)) {
                *s += share / f64::from(SEEDS);
            }
        }
    }
    let mut report = String::new();
    for (i, &(_, name, _, _)) in CUTS.iter().enumerate() {
        report += &format!("{name:<28} cylinder {:>6.2}%  ball {:>6.2}%\n", 100.0 * cylinder[i], 100.0 * ball[i]);
    }
    println!("{report}");
    for (i, &(field, name, _, _)) in CUTS.iter().enumerate() {
        // **Not the basin.** It is the plates', not a noise field with a
        // gain, and its share is the ground's on the ball: since the plates
        // were laid on the ball and their chart shortened to keep the
        // cylinder's land (`plates::BALL_REACH`, step 2c), the land between
        // seventy south and seventy north is 29% here against the
        // cylinder's 38%, whose flat supercontinent crowds those latitudes.
        // `a_globes_plates_still_have_margins_sutures_ranges_and_rift_coasts`
        // holds the land to the cylinder's, over the whole planet.
        if field == SLOW_BASIN {
            continue;
        }
        // Two and a half points, or a fifth of a share that is small: the
        // seeds' own scatter at this many samples is about one point.
        let allowed = 0.025f64.max(0.2 * cylinder[i]);
        assert!(
            (cylinder[i] - ball[i]).abs() <= allowed,
            "{name}: {:.2}% on the cylinder, {:.2}% on the ball\n{report}",
            100.0 * cylinder[i],
            100.0 * ball[i]
        );
    }
}

/// **A globe's ground poleward of sixty-six degrees is the sphere's share
/// of it, 8.6%**, where the cylinder had 26.7%: the rows' rings summed,
/// pole to pole. And its land there, which on the cylinder was more than a
/// third of all the land (the ice counted), weighs what the same ground
/// weighs on a ball.
#[test]
fn the_share_of_the_planet_poleward_of_sixty_six_degrees_is_the_spheres() {
    let globe = planet(1, Edition::Globe);
    let cylinder = planet(1, Edition::Catchments);
    let lap = globe.lap().expect("a planet");
    let quarter = lap.circumference() / 4;
    let equator = super::planet::equator_row(lap);
    let (mut polar, mut all) = (0.0, 0.0);
    for pz in ((equator - quarter)..(equator + quarter)).step_by(CHUNK_SIZE_Z) {
        let ring = globe.ring_of(pz);
        all += ring;
        if globe.degrees_north(pz + CHUNK_SIZE_Z as i32 / 2).abs() >= 66.0 {
            polar += ring;
        }
    }
    let share = polar / all;
    assert!((share - 0.086).abs() < 0.005, "poleward of 66 degrees is {:.1}% of the globe", 100.0 * share);

    // The land, by the overview's cells weighed by the ground each stands
    // for: its row's ring on the globe, the lap on the cylinder.
    let land_poleward = |gen: &WorldGen| {
        let map = gen.planet_overview(180, 90).expect("a planet");
        let (mut polar, mut all) = (0.0, 0.0);
        for row in 0..90 {
            let latitude = 90.0 - (row as f64 + 0.5) * 2.0;
            let (_, pz) = gen.column_at(lap, latitude, 0.0);
            let weight = gen.ring_of(pz);
            for column in 0..180 {
                if map.at(column, row).land {
                    all += weight;
                    if latitude.abs() >= 66.0 {
                        polar += weight;
                    }
                }
            }
        }
        polar / all
    };
    let (on_globe, on_cylinder) = (land_poleward(&globe), land_poleward(&cylinder));
    println!("land poleward of 66: globe {:.1}%, cylinder {:.1}%", 100.0 * on_globe, 100.0 * on_cylinder);
    assert!(on_cylinder > 0.25, "the cylinder's polar land was {:.1}%", 100.0 * on_cylinder);
    assert!(on_globe < 0.16, "the globe's land poleward of 66 degrees is {:.1}% of its land", 100.0 * on_globe);
}

/// **A globe's rows close round their parallels, and the world's own row is
/// the landing's**: the ring at the origin is the parallel there, the ring
/// at seventy degrees about a third of the equator's, and an older
/// edition's every row is the equator's lap.
#[test]
fn a_globes_rows_are_rings_of_their_parallels_and_an_older_editions_are_the_lap() {
    let globe = planet(3, Edition::Globe);
    let lap = f64::from(globe.circumference().unwrap());
    let at = |gen: &WorldGen, degrees: f64| {
        let (_, pz) = gen.column_at(gen.lap().unwrap(), degrees, 0.0);
        gen.ring_of(pz) / lap
    };
    assert!((at(&globe, 0.0) - 1.0).abs() < 0.01);
    assert!((at(&globe, 70.0) - 70f64.to_radians().cos()).abs() < 0.01, "{}", at(&globe, 70.0));
    assert!((at(&globe, -45.0) - 45f64.to_radians().cos()).abs() < 0.01);
    for edition in [Edition::Waves, Edition::Catchments] {
        let gen = planet(3, edition);
        assert!(!gen.wrap().is_globe());
        assert_eq!(at(&gen, 70.0), 1.0);
    }
    assert!(globe.wrap().is_globe());
}

/// **A landing found with the origin at column nought wakes the player in
/// the same country**: the search reads the planet before the origin is
/// moved (`landed_near`), and a world laid with its origin at the column
/// the search found must put the same longitude under it, or the slow
/// fields the search judged are not the ones the player wakes in.
#[test]
fn a_globes_landing_keeps_the_longitude_the_search_read() {
    let search = planet(5, Edition::Globe);
    let lap = search.lap().unwrap();
    for (latitude, longitude) in [(10.0, 40.0), (55.0, -120.0), (-62.0, 170.0)] {
        // On whole chunks, as every search lays an origin (`landed_near`):
        // a ring is a chunk row's, and an origin inside a row would read
        // its rings off rows a few blocks out of step with the search's.
        let (px, pz) = search.column_at(lap, latitude, longitude);
        let (px, pz) = (px.div_euclid(16) * 16, pz.div_euclid(16) * 16);
        let found = search.longitude_lap(f64::from(px), pz);
        let laid = WorldGen::with_origin(
            5,
            Preset::Normal,
            Zone::Temperate,
            Scale::Planet,
            PlanetSize::Small,
            WorldOrigin { planet_origin: (px, pz), origin_degrees: 45, landed: None, edition: Edition::Globe, seam: None },
        );
        assert!((laid.longitude_lap(f64::from(px), pz) - found).abs() < 1e-9, "at {latitude}, {longitude}");
        // To a hair, not to the bit: the rain shadow's walk upwind lands on
        // whole columns, and a column of a ring far from the search's
        // meridian rounds to its neighbour a block away.
        let (laid_fields, searched) = (laid.slow_exact(px, pz), search.slow_exact(px, pz));
        for (field, (a, b)) in laid_fields.iter().zip(searched).enumerate() {
            assert!((a - b).abs() < 0.01, "slow field {field} under the landing moved: {a} against {b} at {latitude}, {longitude}");
        }
        // ...and home is not sheared: a column a hundred blocks east of the
        // origin is a hundred blocks of its own ring east of it.
        let east = laid.longitude_lap(f64::from(px + 100), pz) - found;
        assert!((east.rem_euclid(1.0) - 100.0 / laid.parallel_of(pz)).abs() < 1e-9);
    }
}

/// **A globe made the way a new world is made** -- the landing search, the
/// origin, the chunks round it -- stands on dry ground, closes its own row
/// round its parallel; and what a chunk costs it against the cylinder is
/// printed, for the plan's "cost per column essentially unchanged".
#[test]
fn a_new_globe_lands_on_dry_ground_and_closes_its_home_row_round_its_parallel() {
    let globe =
        WorldGen::laid_new_in(Edition::Globe, 11, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, None);
    assert_eq!(globe.origin().edition, Edition::Globe);
    // The slow fields under the origin are the ones the search read, with
    // the origin at nought, at that column: the search and the clearing of
    // the regions' borders after it kept the landing's longitude.
    let (ox, oz) = globe.origin().planet_origin;
    let searched = planet(11, Edition::Globe);
    for (field, (a, b)) in globe.slow_exact(ox, oz).iter().zip(searched.slow_exact(ox, oz)).enumerate() {
        assert!((a - b).abs() < 0.01, "slow field {field} at the landing: {a} laid, {b} searched");
    }
    let wrap = globe.wrap();
    assert!(wrap.is_globe());
    let (latitude, _) = globe.coordinates_of(0, 0).expect("a planet");
    let ring = f64::from(wrap.ring(crate::wrap::Row(0)).unwrap()) / f64::from(globe.circumference().unwrap());
    assert!((ring - latitude.to_radians().cos()).abs() < 0.01, "the home row is {ring} of the equator at {latitude}");
    // Dry ground within a chunk or two of the origin: the spawn search
    // takes it from there, and kept off the regions' borders the origin
    // itself may have moved a little (`clear_of_region_borders`).
    let dry = (-4..=4).any(|dz| (-4..=4).any(|dx| globe.height_at(dx * 8, dz * 8) > SEA_LEVEL));
    assert!(dry, "the globe woke its player in open sea");

    // Timed at the same planet chunks in both (the origin at nought, where
    // the two projections agree on the row), and on a second pass: the
    // first builds the drainage regions and the tiles, and what the globe
    // could change is the cost of a column.
    let home = [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, -1), (2, 0)];
    let mut took = [0.0; 2];
    for (spent, gen) in took.iter_mut().zip([&planet(11, Edition::Globe), &planet(11, Edition::Catchments)]) {
        for (x, z) in home {
            let _ = gen.generate_chunk(ChunkPos::new(x, z));
        }
        let started = std::time::Instant::now();
        for (x, z) in home {
            let _ = gen.generate_chunk(ChunkPos::new(x, z));
        }
        *spent = started.elapsed().as_secs_f64() * 1000.0 / home.len() as f64;
    }
    println!("a home chunk, tables built: globe {:.1} ms, cylinder {:.1} ms", took[0], took[1]);
}

/// **The plates on the ball still collide, ride over the sea and rift**:
/// over four seeds, the share of the planet's ground in an active margin,
/// in a suture, under a range, and on land bounded by a rift's coast is
/// there on the globe, and within a factor of the cylinder's. The pieces
/// drift by rotations about their Euler poles now (`plates`, "On a
/// globe"); a sign wrong in one of them pulls every piece back to the wrong
/// place, and the collisions and the margins are the first to go.
#[test]
fn a_globes_plates_still_have_margins_sutures_ranges_and_rift_coasts() {
    let (columns, rows) = (180usize, 90usize);
    // Shares of the ground: margin, suture, ranges, rift-coast land, land.
    let measure = |gen: &WorldGen| {
        let lap = gen.lap().unwrap();
        let layout = gen.plate_layout().unwrap();
        let (mut sums, mut all) = ([0.0f64; 7], 0.0);
        for row in 0..rows {
            let latitude = 90.0 - (row as f64 + 0.5) * 180.0 / rows as f64;
            // The ground a cell stands for: its parallel on the globe, the
            // lap on the cylinder.
            let weight = if gen.globe() { latitude.to_radians().cos() } else { 1.0 };
            for column in 0..columns {
                let longitude = -180.0 + (column as f64 + 0.5) * 360.0 / columns as f64;
                let (px, pz) = gen.column_at(lap, latitude, longitude);
                let c = gen.continents(&layout, px, pz);
                let (basin, rift) = gen.coast_kind(&layout, px, pz);
                let high = latitude.abs() >= 60.0;
                let marks = [
                    c.arc > 0.5,
                    c.suture > 0.5,
                    c.ranges > 0.5,
                    basin > 0.0 && rift,
                    basin > 0.0,
                    c.suture > 0.5 && high,
                    basin > 0.0 && high,
                ];
                for (sum, mark) in sums.iter_mut().zip(marks) {
                    if mark {
                        *sum += weight;
                    }
                }
                all += weight;
            }
        }
        sums.map(|s| s / all)
    };
    let (mut globe, mut cylinder) = ([0.0; 7], [0.0; 7]);
    for seed in 1..=4 {
        for (sum, edition) in [(&mut globe, Edition::Globe), (&mut cylinder, Edition::Catchments)] {
            for (s, share) in sum.iter_mut().zip(measure(&planet(seed, edition))) {
                *s += share / 4.0;
            }
        }
    }
    let names = ["active margin", "suture", "ranges", "rift-coast land", "land", "suture past 60", "land past 60"];
    let report: String = names
        .iter()
        .enumerate()
        .map(|(i, name)| format!("{name:<16} cylinder {:>6.2}%  globe {:>6.2}%\n", 100.0 * cylinder[i], 100.0 * globe[i]))
        .collect();
    println!("{report}");
    for (i, name) in names.iter().enumerate().take(5) {
        assert!(globe[i] > 0.0, "no {name} on the globe\n{report}");
        let ratio = globe[i] / cylinder[i].max(1e-9);
        assert!((0.25..=4.0).contains(&ratio), "{name}: the globe has {ratio:.2} of the cylinder's\n{report}");
    }
}

/// The overview of one seed as a globe and as the cylinder it was, side by
/// side as pictures, for a person to look at: `target/globe/step2c/`, each
/// name begun with `GLOBE_TAG` (a before and an after of one change). The
/// great rivers' links are drawn over the overview in blue, deeper for a
/// bigger basin, where the lattice laid them.
/// `cargo test -p primitive_shared --lib globe_maps -- --ignored`
#[test]
#[ignore = "pictures, run by hand"]
fn globe_maps_of_one_seed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/globe/step2c");
    std::fs::create_dir_all(&dir).expect("target/globe/step2c");
    let seed = std::env::var("GLOBE_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1u32);
    let tag = std::env::var("GLOBE_TAG").unwrap_or_else(|_| "now".to_owned());
    for (name, edition) in [("catchments", Edition::Catchments), ("globe", Edition::Globe)] {
        let gen = planet(seed, edition);
        let (columns, rows) = (720usize, 360usize);
        let map = gen.planet_overview(columns, rows).expect("a planet");
        let mut picture = image::RgbImage::new(columns as u32, rows as u32);
        for row in 0..rows {
            for column in 0..columns {
                let mut colour = map.at(column, row).colour();
                // A grey line every thirty degrees of latitude.
                if (row * 6) % rows == 0 {
                    colour = [128, 128, 128];
                }
                picture.put_pixel(column as u32, row as u32, image::Rgb(colour));
            }
        }
        // The great rivers: a link's ends in the lattice's frame, taken to
        // the overview's longitude and latitude (`trunks`, "On a globe").
        let lap = f64::from(gen.circumference().unwrap());
        let pixel = |(x, z): (f64, f64)| {
            let longitude = x.rem_euclid(lap) / lap * 360.0 - 180.0;
            let latitude = gen.degrees_north(z.round() as i32);
            ((longitude + 180.0) / 360.0 * columns as f64, (90.0 - latitude) / 180.0 * rows as f64)
        };
        let links = gen.trunk_links();
        for &(from, to, km2) in &links {
            let (a, b) = (pixel(from), pixel(to));
            if (a.0 - b.0).abs() > columns as f64 / 2.0 {
                continue;
            }
            let deep = (km2 / 24.0).clamp(0.0, 1.0);
            let colour = [(40.0 * (1.0 - deep)) as u8, (110.0 * (1.0 - deep)) as u8, (255.0 - 90.0 * deep) as u8];
            for step in 0..=16 {
                let t = f64::from(step) / 16.0;
                let (px, py) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                if (0.0..columns as f64).contains(&px) && (0.0..rows as f64).contains(&py) {
                    picture.put_pixel(px as u32, py as u32, image::Rgb(colour));
                }
            }
        }
        println!("{tag} {name} seed {seed}: {} links of great river", links.len());
        picture.save(dir.join(format!("{tag}_overview_{name}_seed{seed}.png"))).expect("png");
        // The globe as it lies on the walked map: each row its ring wide,
        // centred on the landing meridian (the sinusoidal projection).
        if edition == Edition::Globe {
            let lap = gen.lap().unwrap();
            let mut walked = image::RgbImage::from_pixel(columns as u32, rows as u32, image::Rgb([0, 0, 0]));
            for row in 0..rows {
                let latitude = 90.0 - (row as f64 + 0.5) * 180.0 / rows as f64;
                let (_, pz) = gen.column_at(lap, latitude, 0.0);
                let ring = gen.parallel_of(pz) / f64::from(lap.circumference());
                for column in 0..columns {
                    let x = (column as f64 + 0.5) / columns as f64 - 0.5;
                    if x.abs() > ring / 2.0 {
                        continue;
                    }
                    // The landing meridian is at column nought of the
                    // overview here: `planet_only` lays its origin there.
                    let source = ((x / ring).rem_euclid(1.0) * columns as f64).floor() as usize;
                    walked.put_pixel(column as u32, row as u32, image::Rgb(map.at(source.min(columns - 1), row).colour()));
                }
            }
            walked.save(dir.join(format!("{tag}_walked_globe_seed{seed}.png"))).expect("png");
        }
    }
}

/// **Pictures of the seam** (step 3): the globe's overview with the seam
/// drawn in red over it, and the walked map -- each row its ring, centred
/// on home -- with the cut each row of chunks is read from in red.
/// `cargo test -p primitive_shared --lib globe_seam_maps -- --ignored`
/// (`GLOBE_SEEDS=1,2,1337` for the seeds).
#[test]
#[ignore = "pictures, run by hand"]
fn globe_seam_maps() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/globe/step3");
    std::fs::create_dir_all(&dir).expect("target/globe/step3");
    let seeds: Vec<u32> = std::env::var("GLOBE_SEEDS")
        .ok()
        .map(|s| s.split(',').filter_map(|s| s.trim().parse().ok()).collect())
        .unwrap_or_else(|| SEAM_SEEDS.to_vec());
    for seed in seeds {
        let gen = planet(seed, Edition::Globe);
        let lap = gen.lap().expect("a planet");
        let seam = gen.seam().expect("a seam");
        let (columns, rows) = (720usize, 360usize);
        let map = gen.planet_overview(columns, rows).expect("a planet");
        let red = image::Rgb([230, 20, 20]);
        let mut picture = image::RgbImage::new(columns as u32, rows as u32);
        for row in 0..rows {
            for column in 0..columns {
                picture.put_pixel(column as u32, row as u32, image::Rgb(map.at(column, row).colour()));
            }
            let latitude = 90.0 - (row as f64 + 0.5) * 180.0 / rows as f64;
            let column = (seam.longitude_at(latitude) * columns as f64) as u32;
            picture.put_pixel(column.min(columns as u32 - 1), row as u32, red);
        }
        picture.save(dir.join(format!("overview_seam_seed{seed}.png"))).expect("png");
        let origin = gen.planet_origin().0;
        let mut walked = image::RgbImage::from_pixel(columns as u32, rows as u32, image::Rgb([0, 0, 0]));
        for row in 0..rows {
            let latitude = 90.0 - (row as f64 + 0.5) * 180.0 / rows as f64;
            let (_, pz) = gen.column_at(lap, latitude, 0.0);
            let ring = gen.parallel_of(pz);
            let share = ring / f64::from(lap.circumference());
            for column in 0..columns {
                let x = (column as f64 + 0.5) / columns as f64 - 0.5;
                if x.abs() > share / 2.0 {
                    continue;
                }
                // Home is at the middle; a walked column's longitude is
                // home's and its share of the ring east of it.
                let longitude = gen.longitude_lap(f64::from(origin) + x * f64::from(lap.circumference()), pz);
                let source = (longitude * columns as f64).floor() as usize;
                walked.put_pixel(column as u32, row as u32, image::Rgb(map.at(source.min(columns - 1), row).colour()));
            }
            // The cut, in the ring centred on home.
            let east = (f64::from(gen.cut_column(pz) - origin) / ring + 0.5).rem_euclid(1.0) - 0.5;
            let column = ((east * share + 0.5) * columns as f64) as u32;
            walked.put_pixel(column.min(columns as u32 - 1), row as u32, red);
        }
        walked.save(dir.join(format!("walked_seam_seed{seed}.png"))).expect("png");
        println!("seed {seed}: the seam drowned {} cells", seam.drowned());
    }
}

/// **The tube is ice from wall to wall**: every column of every row past
/// the latitude whose parallel is the least ring, on a globe of each of
/// two seeds, is under the whole of the sheet.
#[test]
fn the_polar_tube_is_ice_from_wall_to_wall() {
    for seed in [1, 2] {
        let globe = planet(seed, Edition::Globe);
        let lap = globe.lap().unwrap();
        let tube = (f64::from(crate::wrap::P_MIN) / f64::from(lap.circumference())).acos().to_degrees();
        for latitude in [tube + 0.05, (tube + 90.0) / 2.0, 89.9, -tube - 0.05, -89.9] {
            for step in 0..64 {
                let (px, pz) = globe.column_at(lap, latitude, -180.0 + f64::from(step) * 5.625);
                let cap = globe.polar_cap(px, pz);
                assert!(cap >= 0.999, "seed {seed}: {cap} of the sheet at {latitude:.2}, column {px}");
            }
        }
    }
}

/// **The cap's edge has no step at the meridian opposite home**: there, a
/// globe's columns jump from half a ring east of the landing meridian to
/// half a ring west of it, and a field periodic in the equator's lap read
/// either side of that line was two different fields -- the edge of the
/// ice stood a band of latitude higher on one side. Read on the ball
/// (`planet::cap_noise`), the two sides of the line are one country.
#[test]
fn the_polar_caps_edge_has_no_step_at_the_meridian_opposite_home() {
    let globe = planet(1, Edition::Globe);
    let lap = globe.lap().unwrap();
    let (mut worst, mut seen) = (0.0f64, 0);
    for tenth in 600..880 {
        let latitude = f64::from(tenth) / 10.0;
        let (_, pz) = globe.column_at(lap, latitude, 0.0);
        // The far meridian of `planet_only`'s origin at column nought: half
        // the parallel either way (`parallel_of`, what longitude is read
        // over), a block apart on the ball.
        let ring = globe.parallel_of(pz);
        let (east, west) = ((ring / 2.0).floor() as i32 - 1, -((ring / 2.0).floor() as i32));
        let (a, b) = (globe.polar_cap(east, pz), globe.polar_cap(west, pz));
        worst = worst.max((a - b).abs());
        seen += 1;
    }
    assert!(seen > 0);
    assert!(worst < 0.2, "the cap steps by {worst:.2} of the sheet across the far meridian");
}

/// **The great rivers on a globe's lattice all reach the sea, and the
/// lattice is the ball's** (`trunks`, "On a globe"), on two small globes:
///
/// * from every node a great river is drawn from, the walk down its links
///   ends in the sea, the country only growing;
/// * every node reads its country at its own row's column of its longitude,
///   within half that row's ring of the landing meridian -- laid at columns
///   of the equator's lap, a node past half a ring read a longitude another
///   node had already read;
/// * the lattice's cells count the ball's ground: all of them together are
///   the sphere's area, 2/π of the cylinder's, to a percent;
/// * a column a player stands on at the middle of a drawn link -- the river's
///   own line, taken back through the bend and into the walked grid -- is
///   told it stands in that river (`trunk_reach`), so the way in through a
///   column's longitude finds the line the frame laid.
#[test]
fn the_great_rivers_on_the_sphere_lattice_all_reach_the_sea() {
    for seed in [1, 2] {
        let globe = planet(seed, Edition::Globe);
        let nodes = globe.trunk_nodes();
        let links = globe.trunk_links();
        let (mut mouths_seen, mut rivers) = (std::collections::HashSet::new(), 0);
        for (start, &(_, sea, drawn, _)) in nodes.iter().enumerate() {
            if !drawn {
                continue;
            }
            rivers += 1;
            assert!(!sea, "seed {seed}: a great river drawn from the sea at node {start}");
            let mut at = start;
            for _ in 0..nodes.len() {
                let (down, sea, drawn, area) = nodes[at];
                if sea {
                    mouths_seen.insert(at);
                    break;
                }
                assert!(drawn, "seed {seed}: the great river from node {start} stops on land at {at}");
                let next = down.expect("land that drains nowhere");
                assert!(nodes[next].3 > area, "seed {seed}: the country under a great river shrank at {next}");
                at = next;
            }
            assert!(nodes[at].1, "seed {seed}: the great river from node {start} runs in a ring");
        }
        assert!(rivers >= 40, "seed {seed}: only {rivers} links of great river on a globe");
        assert!(mouths_seen.len() >= 4, "seed {seed}: the great rivers reach the sea at {} places", mouths_seen.len());

        let origin = globe.planet_origin().0;
        for &(from, _, _) in &links {
            let column = globe.trunk_column(from.0, from.1);
            let half = globe.parallel_of(from.1.round() as i32) / 2.0;
            assert!(
                f64::from(column - origin).abs() <= half + 1.0,
                "seed {seed}: a node at {from:?} reads column {column}, past half its ring ({half:.0}) from home"
            );
        }

        // Every node's own count ends in exactly one node that drains
        // nowhere (the sea and the ice), so those hold the planet's whole.
        let total: f64 = nodes.iter().filter(|n| n.0.is_none()).map(|n| f64::from(n.3)).sum();
        let ball = total / nodes.len() as f64 / f64::from(super::trunks::GLOBE_UNIT);
        assert!(
            (ball / std::f64::consts::FRAC_2_PI - 1.0).abs() < 0.01,
            "seed {seed}: the lattice counts {ball:.4} of the cylinder's ground, the ball is {:.4}",
            std::f64::consts::FRAC_2_PI
        );

        let (_, spacing) = globe.trunk_mouths();
        let (mut asked, mut worst) = (0, 0.0f64);
        for &(from, to, _) in links.iter().step_by(3).take(300) {
            let middle = (0.5 * (from.0 + to.0), 0.5 * (from.1 + to.1));
            let (x, z) = globe.trunk_unbend(spacing, middle.0, middle.1);
            let (gx, gz) = (globe.trunk_column(x, z), z.round() as i32);
            let reach = globe
                .trunk_reach(gx, gz)
                .unwrap_or_else(|| panic!("seed {seed}: no great river at the middle of the link from {from:?}"));
            worst = worst.max(reach.distance);
            asked += 1;
        }
        println!("seed {seed}: {rivers} links, {} mouths, {asked} middles asked, the farthest {worst:.1} blocks off", mouths_seen.len());
        assert!(asked >= 30, "seed {seed}: only {asked} links asked");
        assert!(worst < 4.0, "seed {seed}: a column on a link's middle is {worst:.1} blocks from its river");
    }
}

/// **What the great rivers' lattice costs to build**, Small and Earth, on
/// the globe beside the cylinder, the four built one after another in one
/// process: the plan's "trunk-lattice times" for step 2c, without the
/// chunks `globe_costs_side_by_side` also draws.
/// `cargo test -p primitive_shared --lib globe_trunk_lattice -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, run by hand"]
fn globe_trunk_lattice_costs() {
    for size in [PlanetSize::Small, PlanetSize::Earth] {
        for edition in [Edition::Catchments, Edition::Globe, Edition::Catchments, Edition::Globe] {
            let gen = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, size).in_edition(edition);
            let started = std::time::Instant::now();
            let _ = gen.drainage_fresh();
            println!("{size:?} {edition:?}: trunk lattice {:.2} s", started.elapsed().as_secs_f64());
        }
    }
}

/// **What the globe costs, beside the cylinder**, for the plan's
/// "Measurements": the trunk lattice's build and a chunk, Small and Earth,
/// in both editions. The chunks are the same planet chunks in both (round
/// the planet's row zero, where `planet_only` lays the origin), timed on a
/// second pass so the regions and the tiles are built; the ground in them
/// differs, since the slow fields moved, so the chunk figure is a mean over
/// sixty-four of them. Run with `--profile quick`:
/// `cargo test --profile quick -p primitive_shared --lib globe_costs -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, run by hand"]
fn globe_costs_side_by_side() {
    let mut report = String::new();
    for size in [PlanetSize::Small, PlanetSize::Earth] {
        for edition in [Edition::Catchments, Edition::Globe] {
            let gen = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, size).in_edition(edition);
            let started = std::time::Instant::now();
            let _ = gen.drainage_fresh();
            let lattice = started.elapsed().as_secs_f64();
            // Scattered over the planet between sixty south and sixty north,
            // so the country under them -- which the slow fields moved -- is
            // a mix of every kind in both editions rather than one wood in
            // one and one steppe in the other.
            let lap = gen.lap().unwrap();
            let mut stream = Stream(99);
            let chunks: Vec<ChunkPos> = (0..48)
                .map(|_| {
                    let (latitude, longitude) = (-60.0 + 120.0 * stream.next(), -180.0 + 360.0 * stream.next());
                    let (px, pz) = gen.column_at(lap, latitude, longitude);
                    ChunkPos::new(px.div_euclid(16), pz.div_euclid(16))
                })
                .collect();
            for &pos in &chunks {
                let _ = gen.generate_chunk(pos);
            }
            let started = std::time::Instant::now();
            for &pos in &chunks {
                let _ = gen.generate_chunk(pos);
            }
            let chunk = started.elapsed().as_secs_f64() * 1_000.0 / chunks.len() as f64;
            // Where it goes: the ground's height alone at the same columns,
            // the plates and a column's longitude by themselves.
            let started = std::time::Instant::now();
            for &pos in &chunks {
                for i in 0..256 {
                    std::hint::black_box(gen.height_at(pos.x * 16 + i % 16, pos.z * 16 + i / 16));
                }
            }
            let height = started.elapsed().as_secs_f64() * 1_000.0 / chunks.len() as f64;
            let started = std::time::Instant::now();
            for i in 0..100_000 {
                std::hint::black_box(gen.planet_continents(i * 7, i % 5_000));
            }
            let plates = started.elapsed().as_secs_f64() * 1e9 / 100_000.0;
            let started = std::time::Instant::now();
            for i in 0..100_000 {
                std::hint::black_box(gen.longitude_lap(f64::from(i * 7), i % 5_000));
            }
            let longitude = started.elapsed().as_secs_f64() * 1e9 / 100_000.0;
            report += &format!(
                "{size:?} {edition:?}: trunk lattice {lattice:.2} s, {chunk:.2} ms a chunk (tables built), \
                 of it {height:.2} ms the heights; plates {plates:.0} ns, longitude {longitude:.0} ns a call\n"
            );
        }
    }
    println!("{report}");
}

/// The seeds the seam is held to: two of the maps' and the strait test's.
const SEAM_SEEDS: [u32; 3] = [1, 2, 1337];

/// The rows of a globe the seam tests cross: every half degree between the
/// caps, as planet rows.
fn seam_rows(gen: &WorldGen) -> Vec<i32> {
    let lap = gen.lap().expect("a planet");
    let cap = super::planet::POLAR_CAP.0;
    (0..(4.0 * cap) as i32)
        .map(|i| f64::from(i) * 0.5 - cap + 0.25)
        .map(|latitude| super::planet::planet_column_for_tests(lap, latitude, 0.0).1)
        .collect()
}

/// The ground a chunk draws at a planet column, before its rivers: read in
/// the copy of the ring the chunks are drawn from (`round_from_cut`), off
/// the slow lattice as a chunk reads it.
fn drawn_ground(gen: &WorldGen, px: i32, pz: i32) -> f64 {
    gen.land_before_rivers(gen.round_from_cut(px, pz), pz).0
}

/// Whether a chunk draws land there, the polar ice not counted: the cap,
/// the pack and the floes are read on the ball, the same on either side
/// of a cut (`WorldGen::ground_for_the_seam`).
fn drawn_land(gen: &WorldGen, px: i32, pz: i32) -> bool {
    let px = gen.round_from_cut(px, pz);
    drawn_ground(gen, px, pz) > f64::from(SEA_LEVEL) && gen.polar_cap(px, pz) <= 0.0
}

/// **The seam runs from ice to ice under open water** (`seam`): found
/// without a drowned cell, and at every half degree between the caps the
/// columns either side of the cut -- the last of the ring and the first --
/// are sea, as the chunks draw them.
#[test]
fn the_seam_runs_from_ice_to_ice_under_open_water() {
    for seed in SEAM_SEEDS {
        let gen = planet(seed, Edition::Globe);
        let started = std::time::Instant::now();
        let seam = gen.seam().expect("a globe has a seam");
        println!("seed {seed}: the seam found in {:.2} s", started.elapsed().as_secs_f64());
        assert_eq!(seam.drowned(), 0, "seed {seed}: the seam had to cross {} cells of land", seam.drowned());
        assert!(gen.seam() == Some(seam.clone()), "seed {seed}: a second ask found another seam");
        let origin = gen.planet_origin().0;
        for pz in seam_rows(&gen) {
            let cut = gen.cut_column(pz);
            assert_eq!(cut.rem_euclid(CHUNK_SIZE_X as i32), 0, "seed {seed}: row {pz}'s cut {cut} is not on a chunk edge");
            let ring = gen.ring_of(pz) as i32;
            assert!(cut <= origin && origin < cut + ring, "seed {seed}: row {pz}'s ring from {cut} does not hold home {origin}");
            for px in [cut - 1, cut] {
                assert!(
                    !drawn_land(&gen, px, pz),
                    "seed {seed}: the ground at {px},{pz} beside the cut stands at {:.1}, over the sea",
                    drawn_ground(&gen, px, pz)
                );
            }
        }
    }
}

/// **No land stands within a kilometre of the seam**, either side, along
/// its parallel, as the chunks draw it -- the copy east of the cut and the
/// copy a ring round on its west.
#[test]
fn no_land_stands_within_a_kilometre_of_the_seam() {
    for seed in SEAM_SEEDS {
        let gen = planet(seed, Edition::Globe);
        let seam = gen.seam().expect("a globe has a seam");
        let (mut asked, mut nearest) = (0, f64::INFINITY);
        for pz in seam_rows(&gen) {
            // The seam's own line, not the chunk edge the cut is moved to.
            let line = gen.column_of_longitude(seam.longitude_at(gen.degrees_north(pz)), pz).floor() as i32;
            for step in -20..=20 {
                asked += 1;
                if drawn_land(&gen, line + step * 50, pz) {
                    nearest = nearest.min(f64::from(step.abs() * 50));
                }
            }
        }
        println!("seed {seed}: {asked} columns asked, the nearest land {nearest} blocks from the seam");
        assert!(nearest.is_infinite(), "seed {seed}: land stands {nearest} blocks from the seam");
    }
}

/// **A great river half a ring from home lies in its valley**: the country
/// the chunks read under a link far from home -- the slow lattice's blend
/// -- is the country the lattice laid the river on, the slow fields exact.
/// On the walked grid the blend read the far side of the planet through
/// the shear, and a sea node there read forty blocks of land (step 2c); in
/// longitude (`scale::slow_in_longitude`) the two agree at every distance
/// from home.
#[test]
fn a_great_river_half_a_ring_from_home_lies_in_its_valley() {
    for seed in [1, 2] {
        let gen = planet(seed, Edition::Globe);
        let origin = gen.planet_origin().0;
        // Near home and far from it: the blend is a blend at home too, and
        // what the shear did was make it worse with distance.
        let (mut near, mut far) = ((0, 0.0f64), (0, 0.0f64));
        for (from, to, _) in gen.trunk_links() {
            let middle = (0.5 * (from.0 + to.0), 0.5 * (from.1 + to.1));
            let (gx, gz) = (gen.trunk_column(middle.0, middle.1), middle.1.round() as i32);
            let away = f64::from(gx - origin).abs() / gen.ring_of(gz);
            let blended = gen.broad_ground(gx, gz);
            let exact = gen.with_exact_slow_forgotten(gx, gz, || gen.broad_ground(gx, gz));
            let off = (blended - exact).abs();
            let side = if away >= 0.35 {
                &mut far
            } else if away < 0.15 {
                &mut near
            } else {
                continue;
            };
            *side = (side.0 + 1, side.1.max(off));
        }
        println!(
            "seed {seed}: the blend at most {:.2} blocks off the exact ground at {} links near home, {:.2} at {} far from it",
            near.1, near.0, far.1, far.0
        );
        assert!(far.0 >= 20 && near.0 >= 5, "seed {seed}: only {} links far from home, {} near", far.0, near.0);
        assert!(
            far.1 <= 2.0 * near.1.max(2.0),
            "seed {seed}: far from home the chunks read a great river's country {:.1} blocks off, at home {:.1}",
            far.1,
            near.1
        );
    }
}

/// Where a coast crosses each row of blocks from `pz` to `pz + rows`,
/// followed from a crossing found near column `px` on the first row: the
/// column at which the drawn ground goes from one side of the sea to the
/// other the same way as at the start, nearest the row before's. `None`
/// when there is no crossing near `px`, or the coast is lost (it turned
/// along the rows, or ran into an inlet wider than the window).
fn coast_by_row(gen: &WorldGen, px: i32, pz: i32, rows: i32) -> Option<Vec<i32>> {
    coast_by_row_on(|x, z| drawn_ground(gen, x, z) > f64::from(SEA_LEVEL), px, pz, rows)
}

/// `coast_by_row` over any reading of the land at a column and a row.
fn coast_by_row_on(land: impl Fn(i32, i32) -> bool, px: i32, pz: i32, rows: i32) -> Option<Vec<i32>> {
    const WINDOW: i32 = 96;
    // The first crossing east of `px - 2000`, every 16 blocks, then to the
    // block row by row.
    let mut at = None;
    let mut last = land(px - 2_000, pz);
    for x in ((px - 2_000)..(px + 2_000)).step_by(16) {
        let here = land(x + 16, pz);
        if here != last {
            at = Some((x, here));
            break;
        }
        last = here;
    }
    let (mut x, east_is_land) = at?;
    let mut coast = Vec::with_capacity(rows as usize);
    for z in pz..pz + rows {
        let crossing = ((x - WINDOW)..(x + WINDOW))
            .filter(|&c| land(c, z) != east_is_land && land(c + 1, z) == east_is_land)
            .min_by_key(|&c| (c - x).abs())?;
        coast.push(crossing);
        x = crossing;
    }
    Some(coast)
}

/// **How far a coast steps sideways at a chunk row's edge, beyond its own
/// slope**: for each edge between two rows of blocks that lie in two chunk
/// rows, the jump across it less the mean of the jumps one row either side;
/// the median of those over the edges. A staircase is a step at every edge
/// and none between; a lean is the same jump at both.
fn step_at_chunk_rows(coast: &[i32], first_row: i32) -> f64 {
    let jump = |i: usize| f64::from(coast[i + 1] - coast[i]);
    let mut steps: Vec<f64> = (1..coast.len() - 2)
        .filter(|&i| (first_row + i as i32 + 1).rem_euclid(CHUNK_SIZE_Z as i32) == 0)
        .map(|i| (jump(i) - 0.5 * (jump(i - 1) + jump(i + 1))).abs())
        .collect();
    steps.sort_by(f64::total_cmp);
    steps[steps.len() / 2]
}

/// **A coast half a ring from home runs without a step at a chunk row**
/// (`planet::parallel_of`). A row's longitude used to be its column over
/// the chunk row's ring, which jumps by a chunk or more from one chunk row
/// to the next, and a coast 16.7 km east of home at fifty degrees north
/// stood as a staircase of 32-block steps, one every sixteen rows (step 5's
/// map). Read over the parallel through each row of blocks, the coast far
/// from home steps at a chunk row's edge no more than one at home does, to
/// two blocks.
#[test]
fn a_coast_half_a_ring_from_home_runs_without_a_step_at_a_chunk_row() {
    let gen = planet(1, Edition::Globe);
    let lap = gen.lap().expect("a planet");
    let origin = gen.planet_origin().0;
    // Eight chunk rows of coast, the first row a chunk row's first.
    let rows = 8 * CHUNK_SIZE_Z as i32;
    let find = |shares: &[f64]| {
        for latitude in [50.0, 45.0, 40.0, 55.0, 35.0, -40.0, -50.0, 30.0, 60.0] {
            for &share in shares {
                let (_, pz) = gen.column_at(lap, latitude, 0.0);
                let pz = pz.div_euclid(CHUNK_SIZE_Z as i32) * CHUNK_SIZE_Z as i32;
                let px = origin + (share * gen.parallel_of(pz)) as i32;
                // On home's side of the cut: the copy the chunks draw.
                if gen.round_from_cut(px - 2_100, pz) != px - 2_100 || gen.round_from_cut(px + 2_100, pz) != px + 2_100 {
                    continue;
                }
                if let Some(coast) = coast_by_row(&gen, px, pz, rows) {
                    return Some((latitude, share, pz, coast));
                }
            }
        }
        None
    };
    let (latitude, share, pz, near) = find(&[0.0, 0.03, -0.03, 0.06, -0.06]).expect("a coast near home");
    let near_step = step_at_chunk_rows(&near, pz);
    println!("near home: {latitude} degrees, {share} of the parallel out: the coast steps {near_step:.1} blocks at a chunk row");
    let (latitude, share, pz, far) = find(&[0.45, -0.45, 0.4, -0.4, 0.35, -0.35]).expect("a coast far from home");
    let far_step = step_at_chunk_rows(&far, pz);
    println!("far from home: {latitude} degrees, {share} of the parallel out: the coast steps {far_step:.1} blocks at a chunk row");
    println!("the far coast, row by row: {far:?}");
    assert!(
        far_step <= near_step + 2.0,
        "{share} of the parallel from home at {latitude} degrees the coast steps {far_step:.1} blocks at every chunk row, at home {near_step:.1}"
    );
}

/// **A drawn column's longitude takes it back to the same column**: every
/// block of a row read at its longitude (`round_from_cut`, then
/// `longitude_lap`) and that longitude's drawn column
/// (`drawn_column_of_longitude`) are one column, across the whole ring
/// from the cut but for the blocks at the cut where the ring and the
/// parallel disagree; and `coordinates_of` and `world_column_at` are each
/// other's inverse there to a block, as the orbit's picker needs.
#[test]
fn a_globes_column_and_its_longitude_take_each_other_back_to_the_block() {
    let gen = planet(1, Edition::Globe);
    let wrap = gen.wrap();
    let mut asked = 0;
    for latitude in (-7..=7).map(|i| f64::from(i) * 10.0 + 3.0) {
        let (_, pz) = gen.column_at(gen.lap().unwrap(), latitude, 0.0);
        let cut = gen.cut_column(pz);
        let ring = gen.ring_of(pz) as i32;
        let margin = (gen.ring_of(pz) - gen.parallel_of(pz)).abs().ceil() as i32 + 2;
        for step in 0..200 {
            let px = cut + margin + (ring - 2 * margin) * step / 199;
            let longitude = gen.longitude_lap(f64::from(px), pz);
            let back = gen.drawn_column_of_longitude(longitude, pz).round() as i32;
            assert_eq!(back, px, "row {pz} ({latitude} degrees): column {px} came back as {back}");
            let (x, z) = gen.off_planet(px, pz);
            let (lat, lon) = gen.coordinates_of(x, z).expect("a planet");
            let (bx, bz) = gen.world_column_at(lat, lon).expect("a planet");
            assert_eq!(bz, z, "row {pz} ({latitude} degrees): came back in another row");
            let off = wrap.east_of(f64::from(x), f64::from(bx), crate::wrap::Row::of_block(z)).abs();
            assert!(off <= 1.0, "row {pz} ({latitude} degrees): world column {x} came back {off} blocks off, at {bx}");
            asked += 1;
        }
    }
    assert!(asked > 2_000);
}

/// **A coast past the cut runs without a step at a chunk row**, read at the
/// world columns the server keeps (`Wrap::rings_from_cuts`). Each row's
/// range used to be centred on home while the generator drew from the cut,
/// so a column between the cut and the end of the range was drawn from the
/// copy a ring away -- a different number in every chunk row -- and the
/// coast there stood as a sawtooth of 77-block steps (step 5b's map). Kept
/// from the cut, every column the server names is the column the generator
/// draws (checked across every row's whole range), and a coast anywhere in
/// it steps at a chunk row's edge no more than it leans.
#[test]
fn a_coast_past_the_cut_runs_without_a_step_at_a_chunk_row() {
    let gen = planet(1, Edition::Globe);
    let lap = gen.lap().expect("a planet");
    let wrap = gen.wrap();
    let (ox, oz) = gen.planet_origin();
    for latitude in (-7..=7).map(|i| f64::from(i) * 10.0 + 3.0) {
        let (_, pz) = gen.column_at(lap, latitude, 0.0);
        let row = crate::wrap::Row::of_block(pz - oz);
        let (west, ring) = (wrap.west(row), wrap.ring(row).expect("a ring"));
        assert!(west <= 0 && 0 < west + ring, "{latitude} degrees: home is outside its row's range from {west}");
        for step in 0..64 {
            let x = west + ring * step / 63 - i32::from(step == 63);
            assert_eq!(gen.round_from_cut(x + ox, pz), x + ox, "{latitude} degrees: the server keeps {x}, the generator draws a ring off");
        }
    }
    // Land as a chunk draws it at a world column the server keeps.
    let land = |x: i32, z: i32| {
        let kept = wrap.wrap_block(x, crate::wrap::Row::of_block(z - oz));
        drawn_ground(&gen, kept + ox, z) > f64::from(SEA_LEVEL)
    };
    let rows = 8 * CHUNK_SIZE_Z as i32;
    let mut found = None;
    'search: for latitude in [50.0, 45.0, 40.0, 55.0, 35.0, -40.0, -50.0, 30.0] {
        let (_, pz) = gen.column_at(lap, latitude, 0.0);
        let pz = pz.div_euclid(CHUNK_SIZE_Z as i32) * CHUNK_SIZE_Z as i32;
        let row = crate::wrap::Row::of_block(pz - oz);
        let (west, ring) = (wrap.west(row), wrap.ring(row).expect("a ring"));
        // West of home, between the cut and home: what a range centred on
        // home kept a ring east of where the generator drew it.
        for share in [0.15, 0.25, 0.35, 0.2, 0.3, 0.1] {
            let x = west + (f64::from(ring) * share) as i32;
            if let Some(coast) = coast_by_row_on(land, x, pz, rows) {
                found = Some((latitude, share, pz, coast));
                break 'search;
            }
        }
    }
    let (latitude, share, pz, coast) = found.expect("a coast past the cut");
    let step = step_at_chunk_rows(&coast, pz);
    println!("{latitude} degrees, {share} of the ring east of the cut: the coast steps {step:.1} blocks at a chunk row; {coast:?}");
    assert!(step <= 2.0, "{latitude} degrees, {share} of the ring east of the cut: the coast steps {step:.1} blocks at every chunk row");
}

/// **What a new globe's seam costs on every size of planet**, one world at
/// a time so nothing else is on the machine's threads: the number the
/// making of a new world waits on (`docs/world/sphere_plan.md`, step 6a).
/// Seed 4242, laid where ANYWHERE lays it. Run with `PRIMITIVE_SEAM_TRACE=1`
/// to see the rounds and the cells read.
#[test]
#[ignore = "a measurement: the seam's cost on every size"]
fn probe_the_seams_cost_on_every_size() {
    for &size in PlanetSize::ALL {
        let gen = WorldGen::laid_new_in(Edition::Globe, 4242, Preset::Normal, Zone::Temperate, Scale::Planet, size, None);
        let started = std::time::Instant::now();
        let seam = gen.seam().expect("a globe has a seam");
        println!("{size:?}: the seam in {:.2} s, {} drowned", started.elapsed().as_secs_f64(), seam.drowned());
    }
}

/// **Two globes of one seed laid at two places are two worlds to every
/// cache.** On a globe a planet column's slow fields hang on the landing
/// meridian (`longitude_lap`), so the same column of the unlaid world the
/// landing search reads and of a world laid half a lap away is two
/// countries off the origin's row. `WorldGen::key` used to leave the origin
/// out: the two shared the per-thread height, coast and gyre tiles and the
/// process's drainage regions, and a thread that had drawn the one handed
/// its tiles to the other -- the ground at a chunk's border hung on what
/// that thread had drawn before. Read one after the other, column by
/// column, each must still be the ground it is alone on a thread of its own.
#[test]
fn two_globes_of_one_seed_laid_apart_never_read_each_others_tiles() {
    // A seed no other test draws, so the process's shared stores hold
    // nothing of it before this test does.
    const SEED: u32 = 0x0CAC_E0F1;
    let unlaid = || WorldGen::planet_only(SEED, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(Edition::Globe);
    let lap = unlaid().lap().unwrap();
    // Near a whole lap east of the unlaid world's meridian: the farther
    // round the origin, the more country a row north moves the slow
    // fields between the two.
    let (px, pz) = unlaid().column_at(lap, 40.0, 170.0);
    let (px, pz) = (px.div_euclid(16) * 16, pz.div_euclid(16) * 16);
    let laid = move || {
        WorldGen::with_origin(
            SEED,
            Preset::Normal,
            Zone::Temperate,
            Scale::Planet,
            PlanetSize::Small,
            WorldOrigin { planet_origin: (px, pz), origin_degrees: 45, landed: None, edition: Edition::Globe, seam: None },
        )
    };
    assert_eq!(unlaid().origin_degrees, laid().origin_degrees, "the two must differ by the origin alone");
    let columns: Vec<(i32, i32)> = (-6..=6).flat_map(|i| (-2..=2).map(move |j| (px + j * 97, pz + i * 600))).collect();
    let read_alone = |gen: WorldGen, columns: Vec<(i32, i32)>| {
        std::thread::spawn(move || columns.iter().map(|&(x, z)| gen.height_on_planet(x, z)).collect::<Vec<i32>>())
            .join()
            .unwrap()
    };
    let laid_alone = read_alone(laid(), columns.clone());
    let unlaid_alone = read_alone(unlaid(), columns.clone());
    let (a, b) = (unlaid(), laid());
    for (i, &(x, z)) in columns.iter().enumerate() {
        let (u, l) = (a.height_on_planet(x, z), b.height_on_planet(x, z));
        assert_eq!(l, laid_alone[i], "the laid world at ({x}, {z}) read the unlaid world's ground");
        assert_eq!(u, unlaid_alone[i], "the unlaid world at ({x}, {z}) read the laid world's ground");
    }
    // ...and the two are two countries there, or a borrowed tile would
    // pass unseen.
    let differ = laid_alone.iter().zip(&unlaid_alone).filter(|(l, u)| l != u).count();
    assert!(differ > columns.len() / 4, "the two places are too alike to show a borrowed tile: {differ} of {} differ", columns.len());
}

/// **A globe's great rivers hang on where its world was landed**, which is
/// why their store is keyed by the whole `WorldGen::key`, origin and all,
/// and why a world landed off the view from orbit builds them again rather
/// than taking the orbit's (`trunks`, "On a globe"). Their lattice is laid
/// in longitude, but each node reads the country at its row's column of
/// that longitude (`trunk_column`), and which column that is moves with the
/// landing meridian: the walked grid shears away from it, and the fields
/// read on the grid rather than the ball -- the erosion, the ridges -- are
/// another country's there. Keyed without the origin, the rivers of the
/// world landed would have been whichever of the two the process drew
/// first. Should this ever start to fail, the network no longer depends on
/// the origin, and the landing's second build (4.5-5.4 s on the Earth-sized
/// globe) can go.
#[test]
fn a_globes_great_rivers_hang_on_where_it_was_landed() {
    const SEED: u32 = 0x0D17_A5E7;
    let unlaid = planet(SEED, Edition::Globe);
    let lap = unlaid.lap().unwrap();
    let rivers = unlaid.drainage_fresh();
    for (latitude, longitude) in [(40.0, 170.0), (-25.0, -60.0)] {
        let (px, pz) = unlaid.column_at(lap, latitude, longitude);
        let laid = WorldGen::with_origin(
            SEED,
            Preset::Normal,
            Zone::Temperate,
            Scale::Planet,
            PlanetSize::Small,
            WorldOrigin { planet_origin: (px, pz), origin_degrees: unlaid.origin_degrees, landed: None, edition: Edition::Globe, seam: None },
        );
        assert_eq!(laid.lap(), Some(lap), "the two must be one planet");
        let theirs = laid.drainage_fresh();
        assert!(theirs != rivers, "the great rivers of a world landed at {latitude}, {longitude} are the orbit's own");
    }
}

/// **The overview formed before its rivers ends as the overview read with
/// them, cell for cell** (`WorldGen::planet_overview_forming`). The rows the
/// view from orbit read before -- every batch waiting on the rivers -- are
/// the reference. Every batch read with its delta questions put off, as the
/// first ones are while the rivers are still building, and settled after,
/// must come out those cells to the bit: the coarse pass is cosmetic, the
/// finished one is the map a landing is chosen from and the picture kept in
/// the world's folder. And the grid has to cross a delta, or a settling that
/// changed nothing would pass unseen.
#[test]
fn the_overview_formed_before_its_rivers_ends_as_the_overview_read_with_them() {
    let gen = planet(1337, Edition::Globe);
    let (columns, rows) = (256, 128);
    let order: Vec<usize> = (0..rows).rev().collect();
    let place = |all: &mut Vec<Option<PlanetCell>>, batch: &[usize], cells: &[PlanetCell]| {
        for (i, &row) in batch.iter().enumerate() {
            for column in 0..columns {
                all[row * columns + column] = Some(cells[i * columns + column]);
            }
        }
    };
    let whole = |all: Vec<Option<PlanetCell>>| -> Vec<PlanetCell> { all.into_iter().map(|c| c.expect("every row came")).collect() };
    let mut read = vec![None; columns * rows];
    for batch in order.chunks(8) {
        place(&mut read, batch, &gen.planet_overview_rows_on(columns, rows, batch, 0).expect("a planet"));
    }
    let read = whole(read);

    let mut put_off = vec![None; columns * rows];
    let mut batches = Vec::new();
    for batch in order.chunks(8) {
        let (cells, off) = gen.put_off_rows(columns, rows, batch, 0).expect("a planet");
        place(&mut put_off, batch, &cells);
        batches.push(off);
    }
    let asked: usize = batches.iter().map(|b| b.asked()).sum();
    let settled = gen.settled_overview(columns, rows, batches);
    for &(row, column, cell) in &settled {
        put_off[row * columns + column] = Some(cell);
    }
    assert!(whole(put_off) == read, "the overview settled after its rivers is not the overview read with them");
    assert!(asked > columns * rows / 4, "only {asked} delta questions put off: the sea is most of a planet");
    assert!(!settled.is_empty(), "no cell of the grid is in a delta, so the settling was not tested");

    // ...and through the forming itself, however far the rivers got before
    // each batch, as the view from orbit reads it.
    let mut formed = vec![None; columns * rows];
    let whole_read = gen.planet_overview_forming(columns, rows, (&order, 8), || 0, |arrived| {
        match arrived {
            Forming::Rows(batch, cells) => place(&mut formed, &batch, &cells),
            Forming::Settled(cells) => {
                for (row, column, cell) in cells {
                    assert!(formed[row * columns + column].is_some(), "a cell settled before its row came");
                    formed[row * columns + column] = Some(cell);
                }
            }
        }
        true
    });
    assert!(whole_read);
    assert!(whole(formed) == read, "the overview formed beside its rivers is not the overview read with them");
    println!("{asked} delta questions put off, {} cells settled by a delta", settled.len());
}
