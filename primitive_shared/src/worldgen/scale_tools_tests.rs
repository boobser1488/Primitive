use super::super::*;
use super::{wide_edge, wide_rim_spread, WIDE_LAKE_CELL, WIDE_LAKE_HIGHEST};
use crate::types::{block_kind, is_branch, BLOCK_BIRCH_LOG, BLOCK_PALM_TRUNK};
use std::collections::HashMap;

fn out_dir() -> Option<String> {
    let dir = std::env::var("PRIMITIVE_SCALE_DUMP").ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn tag() -> String {
    std::env::var("PRIMITIVE_SCALE_TAG").unwrap_or_else(|_| "now".to_string())
}

/// The scale the tools measure: the Earth's, unless told otherwise.
fn measured() -> Scale {
    std::env::var("PRIMITIVE_SCALE").ok().and_then(|name| Scale::parse(&name)).unwrap_or_default()
}

fn world(seed: u32, zone: Zone) -> WorldGen {
    WorldGen::with_scale(seed, Preset::Normal, zone, measured())
}

/// A square of the world, `pixels` samples a side and `step` blocks
/// apart, centred on `centre`: the height and the biome of each sample,
/// row by row. Split over a few threads, because a four-hundred-kilometre
/// map is six hundred thousand columns and each is a dozen noise fields.
fn sample(gen: &WorldGen, centre: (i32, i32), pixels: i32, step: i32) -> Vec<(i32, Biome)> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 6);
    let side = pixels as usize;
    let rows_per = side.div_ceil(threads);
    let mut out = vec![(0, Biome::Ocean); side * side];
    std::thread::scope(|scope| {
        for (band, slice) in out.chunks_mut(rows_per * side).enumerate() {
            scope.spawn(move || {
                for (i, cell) in slice.iter_mut().enumerate() {
                    let row = (band * rows_per + i / side) as i32;
                    let col = (i % side) as i32;
                    let gx = centre.0 + (col - pixels / 2) * step;
                    let gz = centre.1 + (row - pixels / 2) * step;
                    let height = gen.height_at(gx, gz);
                    *cell = (height, gen.biome_from(gx, gz, height));
                }
            });
        }
    });
    out
}

fn palette(biome: Biome) -> [u8; 3] {
    match biome {
        Biome::Ocean => [34, 64, 118],
        Biome::River => [70, 140, 210],
        Biome::Beach => [226, 210, 150],
        Biome::Desert => [230, 204, 126],
        Biome::Savanna => [184, 176, 92],
        Biome::Plains => [134, 184, 96],
        Biome::Forest => [46, 112, 52],
        Biome::DeadForest => [128, 106, 78],
        Biome::BirchForest => [120, 170, 104],
        Biome::Swamp => [66, 104, 86],
        Biome::Bog => [98, 96, 72],
        Biome::Taiga => [52, 98, 90],
        Biome::Tundra => [182, 192, 186],
        Biome::Mountains => [132, 126, 120],
        Biome::SnowyPeaks => [246, 248, 252],
        Biome::IceSheet => [226, 236, 248],
        Biome::Steppe => [200, 196, 112],
        Biome::Hills => [96, 156, 64],
    }
}

/// Draws a sampled square: biome colours, lighter with height, a
/// hillshade off the sample up and to the left, water darker with depth,
/// and a red cross where the world puts a new player.
fn draw(gen: &WorldGen, path: &str, cells: &[(i32, Biome)], centre: (i32, i32), pixels: i32, step: i32) {
    let mut img = image::RgbImage::new(pixels as u32, pixels as u32);
    let at = |row: i32, col: i32| cells[(row * pixels + col) as usize];
    let scale = (step as f32).powf(0.6);
    for row in 0..pixels {
        for col in 0..pixels {
            let (height, biome) = at(row, col);
            let base = palette(biome);
            let rgb = if matches!(biome, Biome::Ocean | Biome::River) {
                let depth = ((SEA_LEVEL - height).max(0) as f32 / 40.0).min(1.0);
                base.map(|c| (c as f32 * (1.0 - depth * 0.6)) as u8)
            } else {
                let up = if row > 0 && col > 0 { at(row - 1, col - 1).0 } else { height };
                let shade = 1.0 + ((height - up) as f32 / scale).clamp(-3.0, 3.0) * 0.08;
                let lift = ((height - SEA_LEVEL) as f32 / 160.0).clamp(0.0, 1.0);
                base.map(|c| (c as f32 * (0.85 + 0.35 * lift) * shade).clamp(0.0, 255.0) as u8)
            };
            img.put_pixel(col as u32, row as u32, image::Rgb(rgb));
        }
    }
    let (sx, sz) = gen.spawn_column();
    let (px, pz) = ((sx - centre.0) / step + pixels / 2, (sz - centre.1) / step + pixels / 2);
    for d in -6..=6 {
        for (x, z) in [(px + d, pz), (px, pz + d)] {
            if (0..pixels).contains(&x) && (0..pixels).contains(&z) {
                img.put_pixel(x as u32, z as u32, image::Rgb([230, 30, 30]));
            }
        }
    }
    img.save(path).expect("write the map");
}

/// The shares a sampled square is made of, as one line.
fn describe(cells: &[(i32, Biome)]) -> String {
    let mut counts: HashMap<Biome, usize> = HashMap::new();
    let (mut land, mut over_line, mut alpine, mut highest) = (0usize, 0usize, 0usize, i32::MIN);
    for &(height, biome) in cells {
        *counts.entry(biome).or_default() += 1;
        if biome != Biome::Ocean {
            land += 1;
            over_line += usize::from(height > SEA_LEVEL + 42);
            alpine += usize::from(height > SEA_LEVEL + 100);
        }
        highest = highest.max(height);
    }
    let mut shares: Vec<(Biome, usize)> = counts.into_iter().collect();
    shares.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    let of_land = |n: usize| n as f64 * 100.0 / land.max(1) as f64;
    let list: Vec<String> = shares
        .iter()
        .filter(|(b, _)| *b != Biome::Ocean)
        .map(|(b, n)| format!("{} {:.1}", b.name(), of_land(*n)))
        .collect();
    format!(
        "land {:.1}% of the square; of the land: over sea+42 {:.1}%, over sea+100 {:.2}%, highest {}; biomes % of land: {}",
        land as f64 * 100.0 / cells.len().max(1) as f64,
        of_land(over_line),
        of_land(alpine),
        highest,
        list.join(", ")
    )
}

/// Four hundred kilometres of each zone, forty of a temperate world and
/// four round its spawn, drawn to `PRIMITIVE_SCALE_DUMP`.
#[test]
#[ignore = "a tool: writes maps of the world at three scales"]
fn scale_maps() {
    let Some(dir) = out_dir() else {
        println!("set PRIMITIVE_SCALE_DUMP to an absolute directory to keep the maps");
        return;
    };
    let tag = tag();
    for &zone in Zone::ALL {
        let gen = world(1337, zone);
        // Half a kilometre a pixel for the temperate world, which is the
        // one looked at closest; a kilometre for the rest.
        let (pixels, step) = if zone == Zone::Temperate { (800, 500) } else { (400, 1000) };
        let started = std::time::Instant::now();
        let cells = sample(&gen, (0, 0), pixels, step);
        let path = format!("{dir}/{tag}_world_400km_{}.png", zone.name());
        draw(&gen, &path, &cells, (0, 0), pixels, step);
        println!("[scale] {} 400 km ({:.1} s): {}", zone.name(), started.elapsed().as_secs_f32(), describe(&cells));
    }
    let gen = world(1337, Zone::Temperate);
    let (sx, sz) = gen.spawn_column();
    for (name, pixels, step) in [("country_40km", 1000, 40), ("detail_4km", 1000, 4)] {
        let cells = sample(&gen, (sx, sz), pixels, step);
        draw(&gen, &format!("{dir}/{tag}_{name}_temperate.png"), &cells, (sx, sz), pixels, step);
        println!("[scale] temperate {name} round spawn: {}", describe(&cells));
    }
    println!("[scale] maps in {dir}");
}

/// What a country is from the point of view of a long walk: water,
/// wood, open ground, desert, cold ground or bare rock.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cover {
    Water,
    Wood,
    Open,
    Desert,
    Cold,
    Rock,
}

fn cover(biome: Biome) -> Cover {
    match biome {
        Biome::Ocean | Biome::River => Cover::Water,
        Biome::Forest | Biome::BirchForest | Biome::Swamp | Biome::Taiga => Cover::Wood,
        Biome::Plains | Biome::Steppe | Biome::Hills | Biome::Savanna | Biome::DeadForest | Biome::Beach => Cover::Open,
        Biome::Desert => Cover::Desert,
        Biome::Tundra | Biome::Bog => Cover::Cold,
        Biome::Mountains | Biome::SnowyPeaks | Biome::IceSheet => Cover::Rock,
    }
}

fn changes<T: PartialEq>(walk: &[T]) -> usize {
    1 + walk.windows(2).filter(|w| w[0] != w[1]).count()
}

/// How far a walk goes before the country changes, at three scales: the
/// biome underfoot, the cover (wood, open, ...), and the mix -- the
/// commonest cover of each four-kilometre stretch, which is the thing
/// that is a forest province or a steppe one.
#[test]
#[ignore = "a measurement, not an assertion"]
fn scale_walks() {
    const LENGTH: i32 = 200_000;
    const STEP: i32 = 25;
    const WINDOW: usize = (4_000 / STEP) as usize;
    for seed in [1337u32, 7, 99] {
        let gen = world(seed, Zone::Temperate);
        let (mut walked, mut biome_runs, mut cover_runs, mut mix_runs, mut windows) = (0i64, 0usize, 0usize, 0usize, 0usize);
        let (mut wood, mut land, mut wet) = (0usize, 0usize, 0usize);
        for line in 0..8 {
            let along_x = line % 2 == 0;
            let offset = (line / 2 - 2) * 37_000 + 1_234;
            let walk: Vec<Biome> = (0..LENGTH / STEP)
                .map(|i| {
                    let along = -LENGTH / 2 + i * STEP;
                    let (gx, gz) = if along_x { (along, offset) } else { (offset, along) };
                    gen.biome_at(gx, gz)
                })
                .collect();
            let covers: Vec<Cover> = walk.iter().map(|&b| cover(b)).collect();
            wood += covers.iter().filter(|&&c| c == Cover::Wood).count();
            land += covers.iter().filter(|&&c| c != Cover::Water).count();
            wet += walk.iter().filter(|&&b| b == Biome::Ocean).count();
            biome_runs += changes(&walk);
            cover_runs += changes(&covers);
            let mixes: Vec<Cover> = covers
                .chunks(WINDOW)
                .map(|window| {
                    let mut counts: HashMap<Cover, usize> = HashMap::new();
                    for &c in window {
                        *counts.entry(c).or_default() += 1;
                    }
                    counts.into_iter().max_by_key(|&(c, n)| (n, c as u8)).map_or(Cover::Water, |(c, _)| c)
                })
                .collect();
            mix_runs += changes(&mixes);
            windows += mixes.len();
            walked += i64::from(LENGTH);
        }
        println!(
            "[scale] seed {seed}, 8 walks of {} km: the biome changes every {:.0} m, the cover every {:.0} m, \
             the four-kilometre mix every {:.1} km ({windows} windows); wood is {:.0}% of the land, sea {:.0}% of the walk",
            LENGTH / 1000,
            walked as f64 / biome_runs as f64,
            walked as f64 / cover_runs as f64,
            walked as f64 / 1000.0 / mix_runs as f64,
            wood as f64 * 100.0 / land.max(1) as f64,
            wet as f64 * 100.0 / (walked / i64::from(STEP)) as f64
        );
    }
}

/// How far a new player walks to the first tree, water, loose or bare
/// stone, and flint lying on the ground, in each zone -- found in the
/// generated chunks, ring by ring out from the spawn chunk.
#[test]
#[ignore = "a measurement, not an assertion"]
fn scale_from_spawn() {
    const MAX_RING: i32 = 40;
    const NAMES: [&str; 4] = ["tree", "water", "stone", "flint"];
    for &zone in Zone::ALL {
        // Per kind: the sum and count of the distances found, the worst,
        // and how many worlds had none in reach.
        let mut found_in: [(f64, usize, f64, usize); 4] = [(0.0, 0, 0.0, 0); 4];
        let (mut chunks_seen, mut tall_chunks) = (0usize, 0usize);
        for seed in 0..6u32 {
            let gen = world(seed, zone);
            let started = std::time::Instant::now();
            let (sx, sz) = gen.spawn_column();
            let search = started.elapsed();
            let (home, _, _) = ChunkPos::from_global(sx, sz);
            let mut best = [f64::MAX; 4];
            for ring in 0..=MAX_RING {
                for cz in -ring..=ring {
                    for cx in -ring..=ring {
                        if cx.abs().max(cz.abs()) != ring {
                            continue;
                        }
                        let pos = ChunkPos::new(home.x + cx, home.z + cz);
                        let chunk = gen.generate_chunk(pos);
                        let (ox, oz) = (pos.x * CHUNK_SIZE_X as i32, pos.z * CHUNK_SIZE_Z as i32);
                        let mut skyline = 0;
                        for lz in 0..CHUNK_SIZE_Z {
                            for lx in 0..CHUNK_SIZE_X {
                                let (gx, gz) = (ox + lx as i32, oz + lz as i32);
                                let ground = gen.height_at(gx, gz);
                                let distance = f64::from((gx - sx) * (gx - sx) + (gz - sz) * (gz - sz)).sqrt();
                                for y in (1..CHUNK_SIZE_Y - 1).rev() {
                                    let id = chunk.get(lx, y, lz);
                                    if id == BLOCK_AIR {
                                        continue;
                                    }
                                    skyline = skyline.max(y as i32);
                                    let open = chunk.get(lx, y + 1, lz) == BLOCK_AIR;
                                    let kind = block_kind(id);
                                    let near_top = y as i32 >= ground - 1;
                                    let hits = [
                                        kind == BLOCK_LOG || kind == BLOCK_BIRCH_LOG || kind == BLOCK_PALM_TRUNK || is_branch(id),
                                        (kind == BLOCK_WATER || kind == BLOCK_ICE) && open,
                                        open && near_top
                                            && matches!(
                                                kind,
                                                BLOCK_PEBBLE | BLOCK_COBBLESTONE | BLOCK_STONE | BLOCK_GRANITE | BLOCK_LIMESTONE | BLOCK_SANDSTONE
                                            ),
                                        kind == BLOCK_FLINT && near_top,
                                    ];
                                    for (slot, hit) in best.iter_mut().zip(hits) {
                                        if hit {
                                            *slot = slot.min(distance);
                                        }
                                    }
                                    if y as i32 <= ground - 2 {
                                        break;
                                    }
                                }
                            }
                        }
                        chunks_seen += 1;
                        tall_chunks += usize::from(skyline >= SEA_LEVEL + 32);
                    }
                }
                let reach = f64::from(ring * CHUNK_SIZE_X as i32);
                if best.iter().all(|&d| d <= reach) {
                    break;
                }
            }
            let line: Vec<String> = NAMES
                .iter()
                .zip(best)
                .map(|(name, d)| if d == f64::MAX { format!("{name} >{} m", MAX_RING * 16) } else { format!("{name} {d:.0} m") })
                .collect();
            println!(
                "[scale] {} seed {seed}: spawn {sx},{sz} in {} (search {:.0} ms): {}",
                zone.name(),
                gen.biome_at(sx, sz).name(),
                search.as_secs_f64() * 1000.0,
                line.join(", ")
            );
            for (tally, d) in found_in.iter_mut().zip(best) {
                if d == f64::MAX {
                    tally.3 += 1;
                } else {
                    *tally = (tally.0 + d, tally.1 + 1, tally.2.max(d), tally.3);
                }
            }
        }
        let line: Vec<String> = NAMES
            .iter()
            .zip(found_in)
            .map(|(name, (sum, n, worst, missing))| {
                let missing = if missing > 0 { format!(" ({missing} not found)") } else { String::new() };
                format!("{name} mean {:.0} m worst {worst:.0} m{missing}", sum / n.max(1) as f64)
            })
            .collect();
        println!(
            "[scale] {} over six seeds: {}; {} of {} chunks scanned reach sea+32",
            zone.name(),
            line.join(", "),
            tall_chunks,
            chunks_seen
        );
    }
}

#[test]
fn the_open_ocean_is_deeper_than_a_dive_and_the_shelf_is_not() {
    // **"Сделай океан глубже".** Measured before the change
    // (`how_deep_the_sea_is`): two hundred kilometres of swimming out
    // from a shore met twenty-two blocks of water at the deepest. The
    // drop existed but was spent over a range of the continent field
    // that only the middle of a basin reaches.
    //
    // Both halves are asserted here because the fix is only right if
    // the second one holds: the coast, the surf and the shelf are the
    // spline's own shallow end and must not have moved a block --
    // beaches, boats and every rule about wading are built on them.
    let gen = world(1337, Zone::Temperate);
    let depth = |continent: f64| SEA_LEVEL as f64 - gen.coast_profile(continent, 0.0);

    assert!(depth(-3.0) > 40.0, "the open ocean is {:.0} blocks deep", depth(-3.0));
    // The foot of the shelf is where the drop has only started -- a
    // fifth of it is spent by here -- and it is already twice the
    // shelf's own ten blocks, which is what makes the break read as a
    // break from the surface.
    assert!(depth(-1.0) > 18.0, "the foot of the shelf is {:.0} blocks down", depth(-1.0));

    // ...and the shallow end, unchanged: the surf is the spline's own.
    for (continent, wanted) in [(-0.26, 59.0), (-0.10, 61.5), (-0.01, 63.0)] {
        let height = gen.coast_profile(continent, 0.0);
        assert!(
            (height - wanted).abs() < 0.01,
            "the coast moved: continent {continent} used to stand at {wanted} and now stands at {height:.2}"
        );
    }
}

/// **How deep the sea is, walked out from a shore.**
///
/// Asked because "сделай океан глубже" needs a number to be answered
/// with: the deep end of `CONTINENT_SPLINE` is a shelf foot, and how
/// much further the open ocean falls is `ABYSS_DROP` alone. This walks
/// straight out to sea from the first beach it finds and reports the
/// depth by distance, which is what a player swimming out actually
/// meets.
#[test]
#[ignore = "a measurement, not an assertion"]
fn how_deep_the_sea_is() {
    for seed in [1337u32, 7] {
        let gen = world(seed, Zone::Temperate);
        // Out along +x from the origin, which is somewhere on a
        // continent: the first wet column is the shore.
        let mut shore = None;
        for x in 0..400_000 {
            if gen.height_at(x, 0) < SEA_LEVEL {
                shore = Some(x);
                break;
            }
        }
        let Some(shore) = shore else {
            println!("[sea] seed {seed}: no sea within 400 km of the origin");
            continue;
        };
        let mut deepest = 0;
        let mut line = String::new();
        for step in [0, 100, 500, 1_000, 5_000, 20_000, 50_000, 100_000, 200_000] {
            let depth = SEA_LEVEL - gen.height_at(shore + step, 0);
            line.push_str(&format!(" {}km:{}", step / 1000, depth.max(0)));
        }
        for step in 0..200_000 {
            deepest = deepest.max(SEA_LEVEL - gen.height_at(shore + step, 0));
        }
        println!("[sea] seed {seed}: shore at x={shore},{line} | deepest in 200 km: {deepest}");
    }
}

/// **The water measured against the Earth's**, a block a metre: every
/// river crossing on long straight walks sorted to the order whose line
/// it is, its width taken square to the channel and its depth at the
/// deepest column; every pond and lake site in a square by diameter and
/// depth; and the open ocean sampled for dry land far from any coast.
///
/// Written for "реки и озёра как в реальном мире" -- the numbers a
/// stream, a river, a pond and a lake are held to came from here, before
/// and after.
#[test]
#[ignore = "a measurement, not an assertion"]
fn how_real_the_water_is() {
    fn percentiles(values: &mut [i32]) -> String {
        if values.is_empty() {
            return "none".to_string();
        }
        values.sort_unstable();
        let at = |share: f64| values[((values.len() - 1) as f64 * share).round() as usize];
        format!("p10 {} p50 {} p90 {} max {}", at(0.1), at(0.5), at(0.9), values[values.len() - 1])
    }
    // `PRIMITIVE_WATER_KM` shortens the walks and skips the ocean and the
    // spawns, for a look from a debug build.
    let quick: Option<i32> = std::env::var("PRIMITIVE_WATER_KM").ok().and_then(|km| km.parse().ok());
    for seed in [1337u32, 7] {
        let gen = world(seed, Zone::Temperate);
        let orders = gen.river_orders();
        // Sixteen walks of forty kilometres, eight each way.
        let length: i32 = quick.map_or(40_000, |km| km * 1_000);
        const LINES: i32 = 16;
        let found: Vec<Vec<(usize, i32, i32)>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..LINES)
                .map(|line| {
                    let gen = &gen;
                    scope.spawn(move || {
                        let along_x = line % 2 == 0;
                        let offset = (line / 2 - 4) * 5_000 + 517;
                        let at = |i: i32| if along_x { (i, offset) } else { (offset, i) };
                        let mut out = Vec::new();
                        let (mut run, mut deepest) = (0, i32::MAX);
                        for i in -length / 2..length / 2 {
                            let (gx, gz) = at(i);
                            let h = gen.height_at(gx, gz);
                            if h < SEA_LEVEL {
                                run += 1;
                                deepest = deepest.min(h);
                                continue;
                            }
                            if run > 0 {
                                let (mx, mz) = at(i - run / 2 - 1);
                                let mh = gen.height_at(mx, mz);
                                if gen.biome_from(mx, mz, mh) == Biome::River {
                                    // The order whose line is nearest, in
                                    // widths of its own channel.
                                    let (x, z) = (f64::from(mx), f64::from(mz));
                                    let mut best: Option<(usize, f64, f64)> = None;
                                    for (index, order) in orders.iter().enumerate() {
                                        let field = gen.river_field(order, x, z);
                                        let sx = (gen.river_field(order, x + 1.0, z) - gen.river_field(order, x - 1.0, z)) / 2.0;
                                        let sz = (gen.river_field(order, x, z + 1.0) - gen.river_field(order, x, z - 1.0)) / 2.0;
                                        let slope = sx.hypot(sz).max(f64::EPSILON);
                                        let across = field.abs() / slope / order.half_width;
                                        let cos = if along_x { sx / slope } else { sz / slope };
                                        if best.is_none_or(|(_, a, _)| across < a) {
                                            best = Some((index, across, cos.abs()));
                                        }
                                    }
                                    if let Some((index, across, cos)) = best.filter(|b| b.1 < 2.0) {
                                        let _ = across;
                                        let width = ((f64::from(run) * cos).round() as i32).max(1);
                                        out.push((index, width, SEA_LEVEL - deepest));
                                    }
                                }
                            }
                            run = 0;
                            deepest = i32::MAX;
                        }
                        out
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().expect("a walk panicked")).collect()
        });
        let km = f64::from(LINES * length) / 1_000.0;
        for (index, order) in orders.iter().enumerate() {
            let crossings: Vec<(usize, i32, i32)> = found.iter().flatten().copied().filter(|c| c.0 == index).collect();
            let mut widths: Vec<i32> = crossings.iter().map(|c| c.1).collect();
            let mut depths: Vec<i32> = crossings.iter().map(|c| c.2).collect();
            println!(
                "[water] seed {seed} order {index} (half width {}): {} crossings in {km:.0} km ({:.1} per 100 km) | width {} | depth {}",
                order.half_width,
                crossings.len(),
                crossings.len() as f64 * 100.0 / km,
                percentiles(&mut widths),
                percentiles(&mut depths)
            );
        }
        // Ponds in a square twelve kilometres a side.
        let cells = 6_000 / gen.pond_cell();
        let (mut diameters, mut depths) = (Vec::new(), Vec::new());
        for cz in -cells..cells {
            for cx in -cells..cells {
                if let Some(lake) = gen.lake_site(cx, cz) {
                    diameters.push(lake.radius * 2 + 1);
                    depths.push(lake.depth);
                }
            }
        }
        println!(
            "[water] seed {seed}: {} ponds in 144 km2 ({:.1} per 100 km2) | across {} | depth {}",
            diameters.len(),
            diameters.len() as f64 * 100.0 / 144.0,
            percentiles(&mut diameters),
            percentiles(&mut depths)
        );
        // Wide lakes in a square sixty-four kilometres a side.
        let cells = 32_000 / WIDE_LAKE_CELL;
        let (mut diameters, mut depths) = (Vec::new(), Vec::new());
        for cz in -cells..cells {
            for cx in -cells..cells {
                if let Some(lake) = gen.wide_lake_site(cx, cz) {
                    diameters.push(lake.radius * 2 + 1);
                    depths.push(lake.depth);
                }
            }
        }
        let area = f64::from(2 * cells * WIDE_LAKE_CELL).powi(2) / 1e6;
        println!(
            "[water] seed {seed}: {} wide lakes in {area:.0} km2 ({:.2} per 100 km2) | across {} | depth {}",
            diameters.len(),
            diameters.len() as f64 * 100.0 / area,
            percentiles(&mut diameters),
            percentiles(&mut depths)
        );
        if quick.is_some() {
            continue;
        }
        // The open ocean: a 512-block lattice over a square eight hundred
        // kilometres a side, counting the deep samples and the dry ones
        // with deep water three kilometres out on every side -- land that
        // is not a coast's.
        let (deep, islands): (usize, usize) = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|band| {
                    let gen = &gen;
                    scope.spawn(move || {
                        let is_deep = |gx: i32, gz: i32| gen.height_at(gx, gz) < SEA_LEVEL - 25;
                        let (mut deep, mut islands) = (0usize, 0usize);
                        for row in (-800 + band * 200)..(-600 + band * 200) {
                            for col in -800..800 {
                                let (gx, gz) = (col * 512, row * 512);
                                let h = gen.height_at(gx, gz);
                                if h < SEA_LEVEL - 25 {
                                    deep += 1;
                                } else if h >= SEA_LEVEL
                                    && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|(dx, dz)| is_deep(gx + dx * 3_000, gz + dz * 3_000))
                                {
                                    islands += 1;
                                }
                            }
                        }
                        (deep, islands)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().expect("a band panicked")).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
        });
        println!(
            "[water] seed {seed}: {deep} deep-ocean samples on a 512-block lattice ({:.0} km2), {islands} dry samples out there ({:.2} per 10 000 km2 of deep ocean)",
            deep as f64 * 0.262_144,
            islands as f64 * 10_000.0 / (deep as f64 * 0.262_144).max(1.0)
        );
    }
    // Where new players wake, so a change to the water can be seen not to
    // have moved one.
    if quick.is_some() {
        return;
    }
    for &zone in Zone::ALL {
        let spawns: Vec<(i32, i32)> = (0..6u32).map(|seed| world(seed, zone).spawn_column()).collect();
        println!("[water] spawns in {}: {spawns:?}", zone.name());
    }
}

#[test]
#[ignore = "scratch"]
fn why_wide_lakes_are_refused() {
    let gen = world(1337, Zone::Temperate);
    let (mut high, mut low, mut n) = (0, 0, 0);
    let mut spreads = Vec::new();
    for cz in -8..8 {
        for cx in -8..8 {
            n += 1;
            let (x, z, radius, _) = gen.wide_lake_candidate(cx, cz);
            let centre = gen.terrain_height(x, z);
            if centre < LAKE_MIN_WATER { low += 1; continue; }
            if centre > WIDE_LAKE_HIGHEST { high += 1; continue; }
            let edge = wide_edge(radius);
            let (mut lo, mut hi) = (i32::MAX, i32::MIN);
            for i in 0..720 {
                let a = f64::from(i) / 720.0 * std::f64::consts::TAU;
                let h = gen.terrain_height(x + (a.cos() * f64::from(edge)) as i32, z + (a.sin() * f64::from(edge)) as i32);
                lo = lo.min(h); hi = hi.max(h);
            }
            spreads.push((radius, centre - SEA_LEVEL, lo - SEA_LEVEL, hi - lo, wide_rim_spread(radius)));
        }
    }
    println!("{n} cells: centre under {low}, over {high}; rest (radius, centre, lowest, spread, allowed): {spreads:?}");
}

/// Rivers by width and lakes by count: the water a walk crosses.
#[test]
#[ignore = "a measurement, not an assertion"]
fn scale_water() {
    for seed in [1337u32, 7] {
        let gen = world(seed, Zone::Temperate);
        // Widths of the water a straight line crosses with land on both
        // sides and a river under the middle of it.
        const LENGTH: i32 = 40_000;
        let bounds = [3, 10, 30, 100, 400, i32::MAX];
        let mut widths = [0usize; 6];
        for line in 0..8 {
            let along_x = line % 2 == 0;
            let offset = (line / 2 - 2) * 9_000 + 517;
            let mut run = 0;
            for i in -LENGTH / 2..LENGTH / 2 {
                let (gx, gz) = if along_x { (i, offset) } else { (offset, i) };
                if gen.height_at(gx, gz) < SEA_LEVEL {
                    run += 1;
                    continue;
                }
                if run > 0 {
                    let middle = i - run / 2 - 1;
                    let (mx, mz) = if along_x { (middle, offset) } else { (offset, middle) };
                    let h = gen.height_at(mx, mz);
                    if gen.biome_from(mx, mz, h) == Biome::River {
                        let slot = bounds.iter().position(|&b| run <= b).unwrap_or(5);
                        widths[slot] += 1;
                    }
                }
                run = 0;
            }
        }
        println!(
            "[scale] seed {seed}, 320 km of walks: river crossings by width 1-3 {}, 4-10 {}, 11-30 {}, 31-100 {}, 101-400 {}, wider {}",
            widths[0], widths[1], widths[2], widths[3], widths[4], widths[5]
        );
        // Ponds in a square six kilometres a side round the origin.
        let cells = 3_000 / LAKE_CELL;
        let mut radii: Vec<i32> = Vec::new();
        for cz in -cells..cells {
            for cx in -cells..cells {
                if let Some(lake) = gen.lake_site(cx, cz) {
                    radii.push(lake.radius);
                }
            }
        }
        let mean = radii.iter().map(|&r| f64::from(r)).sum::<f64>() / radii.len().max(1) as f64;
        println!(
            "[scale] seed {seed}: {} ponds in 36 km2 ({:.1} per 100 km2), mean radius {mean:.1}, widest {}",
            radii.len(),
            radii.len() as f64 * 100.0 / 36.0,
            radii.iter().max().copied().unwrap_or(0)
        );
        // Wide lakes in a square sixty-four kilometres a side.
        let mut wide: Vec<i32> = Vec::new();
        for cz in -32..32 {
            for cx in -32..32 {
                if let Some(lake) = gen.wide_lake_site(cx, cz) {
                    wide.push(lake.radius);
                }
            }
        }
        let mean = wide.iter().map(|&r| f64::from(r)).sum::<f64>() / wide.len().max(1) as f64;
        println!(
            "[scale] seed {seed}: {} wide lakes in {} km2 ({:.2} per 100 km2), mean radius {mean:.1}, widest {}",
            wide.len(),
            64 * 64 * WIDE_LAKE_CELL / 1_000 * WIDE_LAKE_CELL / 1_000,
            wide.len() as f64 * 100.0 / (64.0 * 64.0 * f64::from(WIDE_LAKE_CELL).powi(2) / 1e6),
            wide.iter().max().copied().unwrap_or(0)
        );
    }
}
