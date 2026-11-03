//! **Measurements for the planet as a ball** (`docs/world/sphere_plan.md`,
//! step 0): the numbers the globe is judged against, read off the
//! generator as it stands -- the cylinder. Tools, not checks: every test
//! here is `#[ignore]`d and prints what it measured, and writes it to
//! `target/globe/` for the plan's "Measurements".
//!
//! `cargo test -p primitive_shared --lib globe_measure -- --ignored --nocapture`
//! (`GLOBE_SEEDS=<n>` for the seed count of the census, twenty by default).

use super::planet::POLAR_CAP;
use super::*;

const COLUMNS: usize = 360;
const ROWS: usize = 180;

fn planet(seed: u32, size: PlanetSize) -> WorldGen {
    WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, size)
}

fn out_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/globe");
    std::fs::create_dir_all(&dir).expect("target/globe");
    dir
}

fn seeds() -> u32 {
    std::env::var("GLOBE_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(20)
}

/// The land share per ten-degree band of latitude, on the cylinder: which
/// share of each band is land, and which share of all the planet's land
/// lies in it -- on the cylinder, where every band is as big as the
/// equator's, and as the same land would weigh on a ball (cos φ).
#[test]
#[ignore = "a measurement, run by hand"]
fn globe_measure_land_share_by_band() {
    let mut report = String::new();
    for size in [PlanetSize::Small, PlanetSize::Earth] {
        let (mut land, mut cells) = ([0usize; 18], [0usize; 18]);
        let mut sphere_land = [0f64; 18];
        let mut took = Vec::new();
        for seed in 1..=3u32 {
            let gen = planet(seed, size);
            let started = std::time::Instant::now();
            let map = gen.planet_overview(COLUMNS, ROWS).expect("a planet");
            took.push(started.elapsed().as_secs_f64());
            for row in 0..ROWS {
                let band = row * 18 / ROWS;
                let lat = (90.0 - (row as f64 + 0.5)).to_radians();
                for column in 0..COLUMNS {
                    cells[band] += 1;
                    if map.at(column, row).land {
                        land[band] += 1;
                        sphere_land[band] += lat.cos();
                    }
                }
            }
        }
        let all_land: usize = land.iter().sum();
        let all_sphere: f64 = sphere_land.iter().sum();
        report += &format!(
            "{size:?}, seeds 1-3, {COLUMNS}x{ROWS}; overview {:.2} s a seed (quick profile)\n band       land share   of all land: cylinder   on a ball\n",
            took.iter().sum::<f64>() / took.len() as f64
        );
        for band in 0..18 {
            let north = 90 - band as i32 * 10;
            report += &format!(
                " {:>3}..{:>3}   {:>6.1}%      {:>6.1}%               {:>6.1}%\n",
                north - 10,
                north,
                100.0 * land[band] as f64 / cells[band] as f64,
                100.0 * land[band] as f64 / all_land as f64,
                100.0 * sphere_land[band] / all_sphere,
            );
        }
        // Poleward of 66 degrees: the bands 66..90 either side, by row.
        let (mut polar, mut polar_sphere) = (0usize, 0f64);
        for seed in 1..=1u32 {
            let map = planet(seed, size).planet_overview(COLUMNS, ROWS).expect("a planet");
            let (mut all, mut all_s) = (0usize, 0f64);
            for row in 0..ROWS {
                let lat = 90.0 - (row as f64 + 0.5);
                for column in 0..COLUMNS {
                    if map.at(column, row).land {
                        all += 1;
                        all_s += lat.to_radians().cos();
                        if lat.abs() >= 66.0 {
                            polar += 1;
                            polar_sphere += lat.to_radians().cos();
                        }
                    }
                }
            }
            report += &format!(
                " seed 1: land poleward of 66 deg is {:.1}% of the land on the cylinder, {:.1}% weighed as a ball\n\n",
                100.0 * polar as f64 / all as f64,
                100.0 * polar_sphere / all_s
            );
        }
    }
    println!("{report}");
    std::fs::write(out_dir().join("land_share.txt"), &report).expect("write");
}

/// The seam census: on the overview's grid, whether a path from the polar
/// ice to the polar ice runs through open sea with at least a kilometre of
/// sea either side, and where it does not, how many grid cells of land (or
/// of sea too narrow) the narrowest crossing has to drown.
///
/// The sea is eroded by a kilometre -- a cell is sea for the seam only if
/// every cell within a kilometre is sea -- and the crossing is a 0-1 search
/// from the northern cap to the southern: free through eroded sea and
/// through the caps (poleward of `POLAR_CAP.0`, ice whatever the sea
/// does), one cell of strait for every other cell. x closes round the lap.
#[test]
#[ignore = "a measurement, run by hand"]
fn globe_measure_seam_census() {
    let mut report = String::new();
    for size in PlanetSize::ALL.iter().copied() {
        let lap = f64::from(size.circumference());
        let cell = lap / COLUMNS as f64;
        let reach = (1_000.0 / cell).ceil() as i32;
        let mut free = 0;
        let mut straits = Vec::new();
        let mut took = 0.0;
        for seed in 1..=seeds() {
            let gen = planet(seed, size);
            let started = std::time::Instant::now();
            let map = gen.planet_overview(COLUMNS, ROWS).expect("a planet");
            took += started.elapsed().as_secs_f64();
            let cap = |row: usize| (90.0 - (row as f64 + 0.5)).abs() >= POLAR_CAP.0;
            let sea = |c: i32, r: i32| -> bool {
                if r < 0 || r >= ROWS as i32 {
                    return true;
                }
                cap(r as usize) || !map.at(c.rem_euclid(COLUMNS as i32) as usize, r as usize).land
            };
            let open = |c: i32, r: i32| -> bool {
                (-reach..=reach).all(|dr| (-reach..=reach).all(|dc| dc * dc + dr * dr > reach * reach || sea(c + dc, r + dr)))
            };
            let open: Vec<bool> =
                (0..ROWS * COLUMNS).map(|i| open((i % COLUMNS) as i32, (i / COLUMNS) as i32)).collect();
            // 0-1 breadth-first search from the top row.
            let mut cost = vec![u32::MAX; ROWS * COLUMNS];
            let mut queue = std::collections::VecDeque::new();
            for c in 0..COLUMNS {
                let step = u32::from(!open[c]);
                cost[c] = step;
                if step == 0 {
                    queue.push_front(c);
                } else {
                    queue.push_back(c);
                }
            }
            while let Some(i) = queue.pop_front() {
                let (c, r) = ((i % COLUMNS) as i32, (i / COLUMNS) as i32);
                for (dc, dr) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nr = r + dr;
                    if nr < 0 || nr >= ROWS as i32 {
                        continue;
                    }
                    let j = nr as usize * COLUMNS + (c + dc).rem_euclid(COLUMNS as i32) as usize;
                    let step = u32::from(!open[j]);
                    if cost[i] + step < cost[j] {
                        cost[j] = cost[i] + step;
                        if step == 0 {
                            queue.push_front(j);
                        } else {
                            queue.push_back(j);
                        }
                    }
                }
            }
            let best = cost[(ROWS - 1) * COLUMNS..].iter().copied().min().unwrap_or(u32::MAX);
            if best == 0 {
                free += 1;
            } else {
                straits.push(best);
            }
        }
        straits.sort_unstable();
        let km = |cells: u32| f64::from(cells) * cell / 1_000.0;
        report += &format!(
            "{size:?} ({} km a cell, sea eroded by {reach} cells): {free} of {} seeds have an open seam; \
             the rest need a strait of {} cells (median {:.1} km, worst {:.1} km); overview {:.2} s a seed (quick profile)\n",
            cell / 1_000.0,
            seeds(),
            if straits.is_empty() { "-".to_string() } else { format!("{:?}", straits) },
            straits.get(straits.len() / 2).map_or(0.0, |&s| km(s)),
            straits.last().map_or(0.0, |&s| km(s)),
            took / f64::from(seeds()),
        );
        // As each size is done: the Earth alone is minutes of overviews.
        println!("{}", report.lines().last().unwrap_or_default());
        let _ = std::fs::write(out_dir().join("seam_census.txt"), &report);
    }
    println!("{report}");
    std::fs::write(out_dir().join("seam_census.txt"), &report).expect("write");
}

/// The baseline costs the globe will be measured against: a chunk, the
/// overview, `landed_near` and the trunk lattice, in the quick profile, with
/// the load written beside them in the plan.
#[test]
#[ignore = "a measurement, run by hand"]
fn globe_measure_baseline_costs() {
    let mut report = String::new();
    for size in [PlanetSize::Small, PlanetSize::Earth] {
        let gen = planet(1337, size);
        let started = std::time::Instant::now();
        let landed = planet(1337, size).landed_near(45.0, 0.0);
        let landing = started.elapsed().as_secs_f64();
        let started = std::time::Instant::now();
        let _ = gen.drainage_fresh();
        let lattice = started.elapsed().as_secs_f64();
        let (sx, sz) = landed.spawn_column();
        let started = std::time::Instant::now();
        let mut made = 0;
        for dz in -2..2 {
            for dx in -2..2 {
                let pos = ChunkPos::new(sx.div_euclid(16) + dx, sz.div_euclid(16) + dz);
                let _ = landed.generate_chunk(pos);
                made += 1;
            }
        }
        let chunk = started.elapsed().as_secs_f64() * 1_000.0 / f64::from(made);
        report += &format!(
            "{size:?}: landed_near {landing:.2} s (with the generator built), trunk lattice {lattice:.2} s, \
             {chunk:.0} ms a chunk ({made} chunks round the spawn), quick profile\n"
        );
    }
    println!("{report}");
    std::fs::write(out_dir().join("baselines.txt"), &report).expect("write");
}

/// **The shear of option (a) on Small, as a picture**: the planet drawn as
/// a player would walk it on rings of their true length -- the sinusoidal
/// projection, centred on the landing meridian -- with a dark line every
/// fifteen degrees of shear (`λ·sin φ`, how far a meridian leans on the
/// walked grid) and the home meridian in white. Home is never sheared; the
/// further east or west and the further from the equator, the more a
/// continent leans. And the numbers: how far the farthest land leans, and
/// how far from home at 45° the lean passes ten degrees.
#[test]
#[ignore = "a measurement, run by hand"]
fn globe_measure_shear_map_on_small() {
    let (width, height) = (720usize, 360usize);
    let gen = planet(1, PlanetSize::Small);
    let lap = f64::from(PlanetSize::Small.circumference());
    let (sx, sz) = gen.spawn_column();
    let (_, home) = gen.coordinates_of(sx, sz).expect("a planet");
    let map = gen.planet_overview(width, height).expect("a planet");
    let mut picture = image::RgbImage::new(width as u32, height as u32);
    let (mut worst, mut land, mut leaning) = (0f64, 0usize, [0usize; 3]);
    for py in 0..height {
        let latitude = 90.0 - (py as f64 + 0.5) * 180.0 / height as f64;
        let (ring, sin) = (latitude.to_radians().cos(), latitude.to_radians().sin());
        // A pixel's width in degrees of longitude on this ring.
        let pixel = 360.0 / width as f64 / ring;
        for px in 0..width {
            // The walked x, as a share of the equator, from home.
            let u = (px as f64 + 0.5) / width as f64 - 0.5;
            let lambda = u / ring * 360.0;
            if lambda.abs() > 180.0 {
                continue;
            }
            let longitude = (home + lambda + 180.0).rem_euclid(360.0) - 180.0;
            let column = (((longitude + 180.0) / 360.0 * width as f64) as usize).min(width - 1);
            let cell = map.at(column, py);
            let shear = (lambda * sin).abs();
            let mut colour = cell.colour();
            if cell.land {
                land += 1;
                worst = worst.max(shear);
                for (at, limit) in [15.0, 30.0, 45.0].iter().enumerate() {
                    if shear > *limit {
                        leaning[at] += 1;
                    }
                }
            }
            if ((lambda * sin) / 15.0).floor() != (((lambda + pixel) * sin) / 15.0).floor() {
                colour = [20, 20, 20];
            }
            if lambda.abs() < pixel / 2.0 {
                colour = [255, 255, 255];
            }
            picture.put_pixel(px as u32, py as u32, image::Rgb(colour));
        }
    }
    let path = out_dir().join("shear_small.png");
    picture.save(&path).expect("png");
    // At 45 degrees a lean of ten degrees is λ = 10 / sin 45 degrees of
    // longitude, walked at cos 45 of the equator's pace.
    let ten_at_45 = (10.0 / 45f64.to_radians().sin()) / 360.0 * lap * 45f64.to_radians().cos();
    let share = |n: usize| 100.0 * n as f64 / land.max(1) as f64;
    let report = format!(
        "Small, seed 1, home at {home:.1} E: the farthest land leans {worst:.0} deg; of the land {:.0}% leans over 15 deg, \
         {:.0}% over 30, {:.0}% over 45; at 45 N a lean of 10 deg is {:.1} km from home. Picture: {}\n",
        share(leaning[0]),
        share(leaning[1]),
        share(leaning[2]),
        ten_at_45 / 1_000.0,
        path.display()
    );
    println!("{report}");
    std::fs::write(out_dir().join("shear.txt"), &report).expect("write");
}
