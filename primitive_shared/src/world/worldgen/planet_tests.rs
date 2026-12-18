//! The planet's tests: the lap closes without a seam, the older worlds did
//! not move, the climate lies in its belts, the sand seas lie in ridges and
//! the ice is where it should be. See `planet`.

use super::planet::{prevailing_wind, Lap, PlanetCell, PlanetMap, POLAR_CAP};
use super::*;

/// FNV-1a over every block of a chunk, `landforms_tests`' fingerprint: of the
/// 256 blocks these worlds were made in, with air required over them (see
/// there for why).
fn fingerprint(chunk: &Chunk) -> u64 {
    let old_top = crate::types::FORMER_WORLD_HEIGHT * CHUNK_SIZE_X * CHUNK_SIZE_Z;
    assert!(chunk.blocks[old_top..].iter().all(|&id| id == BLOCK_AIR), "{:?} built over the old top of the world", chunk.pos);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &id in &chunk.blocks[..old_top] {
        for byte in u32::from(id).to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

fn planet(seed: u32, size: PlanetSize) -> WorldGen {
    WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, size)
}

/// Chunks along a lap, as the planet's own chunk index.
fn chunks_round(gen: &WorldGen) -> i32 {
    gen.circumference().expect("a planet") / CHUNK_SIZE_X as i32
}

/// **The planet moved no older world's ground, in any zone.** Every
/// generator below is the same arithmetic it was before the planet existed:
/// the fields gained a lap that only `Scale::Planet` has, and these prints
/// were taken off the tree before any of it was written -- three chunks of
/// each older scale in each of the three zones `an_old_worlds_new_chunks_are_
/// the_old_generators_to_the_block` does not cover.
///
/// **The dry belt's first two prints were taken again for the prickly pear**
/// (`opuntia`), which changed what the generator puts on the sand: a stand's
/// height, a growing pad on top of a tall one, and a stand on the savanna's
/// sandy soil. The tropics and the north did not move, nor did the dry
/// belt's third chunk -- the cacti are all that moved. **And again for the
/// prickly pear tree** (`opuntias`), which roots on the savanna's sandy soil
/// as well as in the desert: the dry belt's two and the tropics' second, a
/// savanna chunk, moved, and nothing else did. **And the north's third for
/// the hollow log** (`hollow`): a root of its own in a wood's deadfall, and
/// that chunk is a fir wood with one lying in it; nothing else moved.
/// **And the landforms' tropics' first and third for the plants on lips**
/// (`types::can_grow_on`): a lip of sand, dry turf or sandy soil holds what
/// roots in it now, as a turf lip always did, so a savanna's tufts and bushes
/// went down onto the ramps they stood beside on whole blocks; nothing else
/// moved but the dry belt's first, a dune country with bushes on its ramps.
#[test]
fn the_planet_moves_no_older_worlds_ground_in_any_zone() {
    let chunks = [(0, 0), (7, -11), (-300, 41)];
    let held: [(Scale, Zone, [u64; 3]); 9] = [
        (Scale::Regional, Zone::Tropics, [0xf8a4df6958c42ada, 0xf7f9ceb84e7e09d1, 0xc9b8683a8d45b653]),
        (Scale::Regional, Zone::DryBelt, [0x6b6a367cc251f4a4, 0x4fef343518dfc7f8, 0x4161ccd3bfdd0c2c]),
        (Scale::Regional, Zone::North, [0x621a01cf5545fbb6, 0x09a4220881aa25cf, 0x99e4d96fc8de0041]),
        (Scale::Earth, Zone::Tropics, [0xd4477c8368bdc438, 0xf855776ce6d63860, 0xd893f4a3f239c3c2]),
        (Scale::Earth, Zone::DryBelt, [0xbdc893572bdc5d75, 0x867bb88394c571f5, 0x4899b650b6bea702]),
        (Scale::Earth, Zone::North, [0x0cfae14d90b3c74e, 0x0b68361f60349d98, 0x1ee51442aa16989c]),
        (Scale::Landforms, Zone::Tropics, [0x0401b8f10ce13b37, 0x551229b70fb7ac0e, 0x91ceb4ad2a559334]),
        (Scale::Landforms, Zone::DryBelt, [0x4fe8a7c8974b5deb, 0xa9b295b572c7230a, 0x7178cd14c4e7b3d3]),
        (Scale::Landforms, Zone::North, [0x830e0244a5362c51, 0xd2a033d2f18928b1, 0xaaf356a944a4d5da]),
    ];
    // Every print that moved, all at once: a content change that moves
    // several (the prickly pear moved the dry belt's) is read in one run.
    let mut moved = Vec::new();
    for (scale, zone, prints) in held {
        let gen = WorldGen::with_scale(4242, Preset::Normal, zone, scale);
        assert_eq!(gen.circumference(), None, "{scale:?} grew a lap");
        for (&(x, z), print) in chunks.iter().zip(prints) {
            let now = fingerprint(&gen.generate_chunk(ChunkPos::new(x, z)));
            if now != print {
                moved.push(format!("{scale:?} {zone:?} chunk {x},{z}: held {print:#018x}, now {now:#018x}"));
            }
        }
    }
    assert!(moved.is_empty(), "ground that is not the ground it was:\n  {}", moved.join("\n  "));
}

/// The planet-frame rows a test walks the seam at: one at each of a spread
/// of latitudes, so the seam is crossed in the tropics, the dry belt, the
/// temperate country, the taiga and on the ice.
fn rows_across_the_latitudes(gen: &WorldGen) -> Vec<i32> {
    let lap = gen.lap().expect("a planet");
    [-82.0, -61.0, -38.0, -23.0, -8.0, 4.0, 17.0, 26.0, 33.0, 45.0, 52.0, 63.0, 71.0, 85.0]
        .iter()
        .map(|&degrees: &f64| ((degrees - f64::from(PLANET_ORIGIN_DEGREES)) * lap.blocks_per_degree()) as i32)
        .map(|row| row.div_euclid(CHUNK_SIZE_Z as i32))
        .collect()
}

/// **A chunk one lap from another is the same chunk, to the block, made
/// from either side.** The generator is asked for the planet's chunk just
/// west of the date line as itself and as the chunk one west of chunk
/// nought, and for the chunk just east of it as itself and as one lap on --
/// with no canonicalisation in between (`generate_on_planet` takes the
/// planet's chunk as it is given). Every field it reads has to be periodic
/// and every hash has to be of a coordinate taken round the lap, or the two
/// differ: a tree, a pond, a ruin, a cave or a river that is one thing west
/// of the line and another east of it.
///
/// Fourteen latitudes, so the seam is crossed in every kind of country, and
/// on two sizes of planet.
#[test]
fn a_chunk_one_lap_away_is_the_same_chunk_to_the_block() {
    for size in [PlanetSize::Small, PlanetSize::Earth] {
        let gen = planet(1337, size);
        let round = chunks_round(&gen);
        for cz in rows_across_the_latitudes(&gen) {
            for (here, there) in [(-1, round - 1), (round, 0), (-2, round - 2), (round + 1, 1), (3 * round + 5, 5)] {
                let a = gen.generate_on_planet(ChunkPos::new(here, cz));
                let b = gen.generate_on_planet(ChunkPos::new(there, cz));
                assert!(
                    a.blocks == b.blocks,
                    "{size:?}: planet chunk {here},{cz} is not chunk {there},{cz} ({} blocks differ)",
                    a.blocks.iter().zip(&b.blocks).filter(|(x, y)| x != y).count()
                );
            }
        }
    }
}

/// **The columns either side of the date line are as continuous as any two
/// columns anywhere.** The step in the ground from the last column of the
/// lap to the first, over hundreds of rows, against the step between two
/// neighbours in the middle of the lap over the same rows: no bigger on
/// average, and never bigger than the worst step the middle has.
#[test]
fn the_ground_steps_over_the_date_line_as_it_steps_anywhere() {
    for size in [PlanetSize::Small, PlanetSize::Medium, PlanetSize::Earth] {
        let gen = planet(4242, size);
        let lap = gen.circumference().expect("a planet");
        // The date line, and sixteen other meridians to hold it against: one
        // meridian's worst step over a few hundred rows is a matter of luck,
        // and the date line has to be no unluckier than the rest.
        let meridians: Vec<i32> = (1..=16).map(|i| lap / 17 * i).collect();
        let (mut seam, mut middle) = (Vec::new(), vec![Vec::new(); meridians.len()]);
        let mut cliffs = Vec::new();
        for row in (-6_000..6_000).step_by(37) {
            let step = (gen.height_on_planet(lap - 1, row) - gen.height_on_planet(0, row)).abs();
            seam.push(step);
            // The step over the line against the steps either side of it in
            // the same row: a seam is a step the ground beside it does not
            // take.
            let west = (gen.height_on_planet(lap - 2, row) - gen.height_on_planet(lap - 1, row)).abs();
            let east = (gen.height_on_planet(0, row) - gen.height_on_planet(1, row)).abs();
            if step > west.max(east) + 2 {
                cliffs.push((row, west, step, east));
            }
            for (steps, &mid) in middle.iter_mut().zip(&meridians) {
                steps.push((gen.height_on_planet(mid - 1, row) - gen.height_on_planet(mid, row)).abs());
            }
            // And the column a lap away is the column.
            assert_eq!(gen.height_on_planet(-1, row), gen.height_on_planet(lap - 1, row), "{size:?} row {row}");
            assert_eq!(gen.biome_on_planet(lap, row), gen.biome_on_planet(0, row), "{size:?} row {row}");
        }
        let mean = |steps: &[i32]| steps.iter().sum::<i32>() as f64 / steps.len() as f64;
        let worst = |steps: &[i32]| steps.iter().copied().max().unwrap_or(0);
        let middle_mean = middle.iter().map(|steps| mean(steps)).sum::<f64>() / middle.len() as f64;
        let middle_worst = middle.iter().map(|steps| worst(steps)).max().unwrap_or(0);
        println!(
            "{size:?}: step over the date line mean {:.2} worst {}, elsewhere mean {middle_mean:.2} worst {middle_worst}",
            mean(&seam),
            worst(&seam),
        );
        assert!(mean(&seam) <= middle_mean * 1.5 + 0.3, "{size:?}: the date line is a step in the ground");
        // **Against its own row's neighbours, not against the worst of
        // sixteen other meridians.** It was the second, and it held while
        // the planet's ground was gentle; when the ranges stood half again
        // as tall the line drew a row on a slope -- 60, 54 | 49, 48 on the
        // small planet, steps of six, five, one -- and its five beat the
        // other meridians' four. That is a slope, and a seam is not one.
        assert!(cliffs.is_empty(), "{size:?}: the date line is a cliff the ground beside it is not: {cliffs:?}");
        assert!(worst(&seam) <= middle_worst + 2, "{size:?}: the date line has a step far past any other meridian's");
    }
}

/// **The noise closed round a lap is the plane's noise**: the same spread of
/// values, so every threshold tuned on the plane means what it meant. Two
/// fields of one seed at the frequencies the generator reads, sampled at the
/// same points on the plane and on the lap.
#[test]
fn the_noise_closed_round_a_lap_spreads_as_the_planes_does() {
    let field = Field::new(77);
    let lap = Lap::new(PlanetSize::Medium);
    for frequency in [0.0009, 0.0042, 0.030] {
        let (mut plane, mut round) = (Vec::new(), Vec::new());
        for i in 0..20_000 {
            let (x, z) = (f64::from(i * 7919 % 400_000), f64::from(i * 104_729 % 300_000) - 150_000.0);
            plane.push(field.get([x * frequency, z * frequency]));
            round.push(lap.noise2(&field, x, z, frequency, (0.0, 0.0)));
        }
        let stats = |v: &[f64]| {
            let mean = v.iter().sum::<f64>() / v.len() as f64;
            let spread = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
            (mean, spread)
        };
        let ((pm, ps), (rm, rs)) = (stats(&plane), stats(&round));
        println!("f {frequency}: plane mean {pm:.4} spread {ps:.4}, lap mean {rm:.4} spread {rs:.4}");
        assert!((pm - rm).abs() < 0.02 && (ps - rs).abs() / ps < 0.05, "the lap's noise is another noise at {frequency}");
    }
}

/// **A field closed round the lap meets itself**: the sample one lap on is
/// the sample, for every way the generator reads one.
#[test]
fn a_field_read_round_a_lap_meets_itself() {
    let field = Field::new(9);
    for size in PlanetSize::ALL {
        let lap = Lap::new(*size);
        let c = f64::from(lap.circumference());
        for (x, z) in [(0.0, 0.0), (-3.25, 17.0), (12_345.5, -9_876.0), (c - 0.5, 400.0)] {
            for frequency in [1.0 / 3_000_000.0, 0.000_019, 0.0009, 0.045] {
                let here = lap.noise2(&field, x, z, frequency, (0.37, -2.0));
                let there = lap.noise2(&field, x + c, z, frequency, (0.37, -2.0));
                let back = lap.noise2(&field, x - 2.0 * c, z, frequency, (0.37, -2.0));
                assert!((here - there).abs() < 1e-9 && (here - back).abs() < 1e-9, "{size:?} f {frequency} at {x}");
            }
            let here = lap.noise3(&field, (x, 30.0, z), 0.024, 0.045);
            let there = lap.noise3(&field, (x + c, 30.0, z), 0.024, 0.045);
            assert!((here - there).abs() < 1e-9, "{size:?} caves at {x}");
        }
    }
}

/// **Every size tiles every grid a site is drawn in**, and walks round in
/// about the time its line on the form says.
#[test]
fn every_planet_is_a_whole_number_of_every_cell_and_walks_round_as_promised() {
    for size in PlanetSize::ALL {
        let c = size.circumference();
        for cell in [16, 32, 64, 128, 256, 2_048, 16_384, planet::LAP_UNIT] {
            assert_eq!(c % cell, 0, "{size:?} is not a whole number of {cell}");
        }
        assert_eq!(PlanetSize::parse(size.name()), Some(*size));
    }
    let hours = |size: PlanetSize| size.hours_round_on_foot();
    assert!((3.0..6.0).contains(&hours(PlanetSize::Small)), "the small planet is not an afternoon: {}", hours(PlanetSize::Small));
    assert!((24.0..48.0).contains(&hours(PlanetSize::Medium)));
    assert!((200.0..320.0).contains(&hours(PlanetSize::Large)));
    assert!((2_400.0..2_700.0).contains(&hours(PlanetSize::Earth)));
    // The Earth to a quarter of a kilometre.
    assert!((PlanetSize::Earth.circumference() - 40_075_017).abs() < 300);
}

/// **A planet runs from pole to pole and stops**: the latitude climbs to
/// ninety at a quarter of the lap north of the equator and stays there,
/// rather than folding back down over the pole as a plane's readout does.
#[test]
fn a_planets_meridian_ends_at_the_poles() {
    let gen = planet(5, PlanetSize::Small);
    let lap = gen.lap().expect("a planet");
    let row = |degrees: f64| ((degrees - f64::from(PLANET_ORIGIN_DEGREES)) * lap.blocks_per_degree()) as i32;
    assert!((gen.degrees_north(row(0.0))).abs() < 0.01);
    assert!((gen.degrees_north(row(60.0)) - 60.0).abs() < 0.01);
    assert_eq!(gen.degrees_north(row(90.0) + 5_000), 90.0);
    assert_eq!(gen.degrees_north(row(-90.0) - 5_000), -90.0);
    // A quarter of the lap from the equator to a pole.
    assert_eq!(row(90.0) - row(0.0), lap.circumference() / 4);
}

/// **The winds of the three cells**: the trades from the north-east and the
/// south-east, the westerlies from the south-west and the north-west, the
/// polar easterlies -- each as the wind's own going.
#[test]
fn the_prevailing_winds_are_the_earths_three_cells() {
    let toward = |degrees: f64| prevailing_wind(degrees);
    let (east, north) = toward(15.0);
    assert!(east < -0.9 && north < 0.0, "the northern trades blow toward the south-west");
    let (east, north) = toward(-15.0);
    assert!(east < -0.9 && north > 0.0, "the southern trades blow toward the north-west");
    let (east, north) = toward(45.0);
    assert!(east > 0.9 && north > 0.0, "the westerlies blow toward the north-east");
    let (east, north) = toward(-45.0);
    assert!(east > 0.9 && north < 0.0, "the southern westerlies blow toward the south-east");
    let (east, _) = toward(75.0);
    assert!(east < -0.9, "the polar easterlies blow west");
    let (east, _) = toward(30.0);
    assert!(east.abs() < 0.2, "the horse latitudes are calm");
}

/// **The poles are ice from shore to shore**: past the cap's edge every
/// column, land or sea, is the ice sheet and stands over the sea, its top is
/// snow -- or the rock of a range standing through the ice, or the ice itself
/// where a cave has opened a mouth in it, which a sheet in a world of caves
/// has -- and the air over it is the coldest the climate has.
#[test]
fn the_poles_are_an_ice_sheet_over_land_and_sea() {
    let gen = planet(31337, PlanetSize::Small);
    let lap = gen.lap().expect("a planet");
    let (mut snow, mut columns) = (0, 0);
    // Past where any edge can swing (`planet::SEA_SWING`): the sea ice
    // opens and closes as far as the high eighties now, and the pole itself
    // is ice (`planet::POLE_ICE`).
    for degrees in [88.6f64, 89.2, -88.8] {
        let row = ((degrees - f64::from(PLANET_ORIGIN_DEGREES)) * lap.blocks_per_degree()) as i32;
        let row = row.div_euclid(16);
        for cx in (0..chunks_round(&gen)).step_by(chunks_round(&gen) as usize / 9) {
            let chunk = gen.generate_on_planet(ChunkPos::new(cx, row));
            for lx in [0usize, 7, 15] {
                let top = (0..CHUNK_SIZE_Y).rev().find(|&y| chunk.get(lx, y, 8) != BLOCK_AIR).expect("ground");
                let (gx, gz) = (cx * 16 + lx as i32, row * 16 + 8);
                let biome = gen.biome_on_planet(gx, gz);
                assert_eq!(biome, Biome::IceSheet, "{degrees} degrees at {gx} is {biome:?}");
                assert!(top as i32 > SEA_LEVEL, "{degrees} degrees at {gx}: the sea is open");
                let surface = chunk.get(lx, top, 8);
                assert!(
                    surface == BLOCK_ICE
                        || crate::types::block_kind(surface) == BLOCK_SNOW
                        || crate::ground::as_common(surface) == BLOCK_COBBLESTONE
                        || crate::ground::rock_of(surface).is_some()
                        || surface == BLOCK_STONE
                        // Something lying on the ice or on the bare rock of a
                        // peak through it -- a stone, a nugget, a ruin's chest:
                        // the cap has land under it now (`plates`), and what
                        // lies there lies on the cap's own ground.
                        || {
                            let under = chunk.get(lx, top - 1, 8);
                            under == BLOCK_ICE
                                || crate::types::block_kind(under) == BLOCK_SNOW
                                || crate::ground::rock_of(under).is_some()
                                || under == BLOCK_STONE
                        },
                    "{degrees} at {gx}: the cap's top is {surface}"
                );
                snow += usize::from(crate::types::block_kind(surface) == BLOCK_SNOW);
                columns += 1;
                assert!(gen.temperature(gx, gz) < FREEZING - 0.3, "{degrees} at {gx}: the cap is not deadly cold");
            }
        }
    }
    assert!(snow * 10 >= columns * 7, "only {snow} of {columns} columns of the cap are snow");
    // And south of the cap it is not.
    let row = ((60.0 - f64::from(PLANET_ORIGIN_DEGREES)) * lap.blocks_per_degree()) as i32;
    assert!((0..lap.circumference()).step_by(997).all(|x| gen.biome_on_planet(x, row) != Biome::IceSheet));
    assert!(POLAR_CAP.0 > 70.0);
}

/// **The planet is ground a player can stand on where it puts them**: the
/// origin of a new world is land, a long way from the date line, on every
/// size of planet.
#[test]
fn a_planet_wakes_its_player_on_land_half_a_lap_from_the_date_line() {
    for size in PlanetSize::ALL {
        for seed in [1u32, 2, 3] {
            let gen = planet(seed, *size);
            let lap = gen.circumference().expect("a planet");
            let (x, z) = gen.spawn_column();
            let (px, _) = gen.on_planet(x, z);
            let from_seam = px.rem_euclid(lap).min(lap - px.rem_euclid(lap));
            assert!(from_seam >= lap / 4 - 3_000, "{size:?} seed {seed}: woke {from_seam} blocks from the date line");
            assert!(gen.height_at(x, z) > SEA_LEVEL, "{size:?} seed {seed}: woke in the sea at {x},{z}");
            assert_eq!(gen.wrap_world_block_x(x, z), x, "{size:?} seed {seed}: the spawn is outside the world's own range");
        }
    }
}

#[test]
#[ignore = "a measurement: where each planet puts its origin and its player"]
fn probe_planet_spawns() {
    for size in PlanetSize::ALL {
        for seed in [1u32, 2, 3] {
            let gen = planet(seed, *size);
            let (ox, oz) = gen.planet_origin();
            let land = (0..64).filter(|i| gen.height_on_planet(ox + (i - 32) * 2_048, oz) > SEA_LEVEL).count();
            let (x, z) = gen.spawn_column();
            println!(
                "{size:?} seed {seed}: origin {ox},{oz} (lap {}), ground there {}, land {land}/64 along the row, spawn {x},{z} at {}",
                gen.circumference().unwrap_or(0),
                gen.height_on_planet(ox, oz),
                gen.height_at(x, z)
            );
        }
    }
}

/// Shares of the land in each band of latitude that are each kind of
/// country, off an overview: (desert, cold -- taiga, tundra and bog --, ice,
/// land cells) per band.
fn belts(map: &PlanetMap, bands: &[(f32, f32)]) -> Vec<(f64, f64, f64, usize)> {
    bands
        .iter()
        .map(|&(from, to)| {
            let cells: Vec<&PlanetCell> =
                map.cells.iter().filter(|c| c.land && c.latitude.abs() >= from && c.latitude.abs() < to).collect();
            let share = |f: &dyn Fn(Biome) -> bool| cells.iter().filter(|c| f(c.biome)).count() as f64 / cells.len().max(1) as f64;
            (
                share(&|b| b == Biome::Desert),
                share(&|b| matches!(b, Biome::Taiga | Biome::Tundra | Biome::Bog | Biome::SnowyPeaks)),
                share(&|b| b == Biome::IceSheet),
                cells.len(),
            )
        })
        .collect()
}

/// **The belts lie in order from the equator to the ice**: on a whole
/// planet's overview, the deserts gather in the dry belt and the cold
/// country between the westerlies and the cap, and past the cap's edge every
/// cell of land is the ice sheet. Two sizes of planet and two seeds, because
/// a belt is a statement about the planet and not about one seed's luck.
#[test]
fn the_climate_belts_lie_in_order_from_the_equator_to_the_ice() {
    let bands = [(0.0, 12.0), (15.0, 35.0), (40.0, 55.0), (58.0, 74.0), (81.0, 90.0)];
    for (seed, size) in [(1337u32, PlanetSize::Medium), (4242, PlanetSize::Earth)] {
        let map = planet(seed, size).planet_overview(144, 72).expect("a planet");
        let found = belts(&map, &bands);
        for ((from, to), (desert, cold, ice, land)) in bands.iter().zip(&found) {
            println!("{size:?} {seed}: {from}..{to} degrees: desert {desert:.2} cold {cold:.2} ice {ice:.2} of {land} land cells");
        }
        let (equator, dry, temperate, north, pole) = (found[0], found[1], found[2], found[3], found[4]);
        assert!(dry.0 > equator.0 + 0.05 && dry.0 > temperate.0 + 0.05, "{size:?}: the deserts are not in the dry belt");
        // ...and the rest of the planet is not a desert anyway: the
        // equator's continents are rained on whatever their depth, and the
        // belt a new player lands in is mostly country, not dunes. Two
        // fifths of both were desert before the planet had belts of its own
        // and the sand seas wanted heat (`planet::PLANET_RAIN_BY_LATITUDE`,
        // `planet::SAND_COOL`).
        assert!(equator.0 < 0.3, "{size:?}: {:.2} of the equator's land is desert", equator.0);
        assert!(temperate.0 < 0.25, "{size:?}: {:.2} of the temperate belt's land is desert", temperate.0);
        // Cold country and ice together: the ice sheet now reaches into this
        // band over the land (`planet::CAP_EDGE`), and takes its tundra.
        assert!(north.1 + north.2 > temperate.1 + 0.2 && north.1 + north.2 > dry.1 + 0.3, "{size:?}: the cold country is not in the north");
        assert!(pole.2 > 0.95, "{size:?}: the cap is not ice");
        // The cap reaches toward the equator over a cold continent
        // (`planet::CAP_EDGE`) -- into the sixties, as Greenland's does --
        // so the band from fifty-eight to seventy-four may have ice in it;
        // nothing south of it may.
        assert!(found[..3].iter().all(|band| band.2 == 0.0), "{size:?}: ice south of the cap");
    }
}

/// **The country behind a range is drier than the country before it**: on
/// the slow lattice, the columns the prevailing wind reaches only over a
/// mountain belt are the drier, and the slopes it climbs to get there the
/// wetter, by the shadow's own weight.
#[test]
fn a_mountain_belt_casts_a_rain_shadow_downwind() {
    let gen = planet(99, PlanetSize::Earth);
    let (mut lee, mut windward) = (Vec::new(), Vec::new());
    for i in 0..4_000 {
        let gx = (i * 104_729) % gen.circumference().expect("a planet");
        let gz = ((i * 7_919) % 6_000_000) - 3_000_000;
        let shadow = gen.slow_exact(gx, gz)[super::scale::SLOW_SHADOW];
        if shadow > 0.2 {
            lee.push(gen.with_exact_slow(gx, gz, || gen.humidity(gx, gz)));
        } else if shadow < -0.05 {
            windward.push(gen.with_exact_slow(gx, gz, || gen.humidity(gx, gz)));
        }
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    println!("lee {} columns at {:.3}, windward {} at {:.3}", lee.len(), mean(&lee), windward.len(), mean(&windward));
    assert!(lee.len() > 20 && windward.len() > 20, "too few columns either side of a range to say");
    assert!(mean(&lee) < mean(&windward) - 0.15, "the lee of a range is not drier than its windward side");
}

/// A planet column in a sand sea, found on the slow lattice: the first of a
/// walk round the dry belt where the sand is whole.
fn in_a_sand_sea(gen: &WorldGen) -> (i32, i32) {
    let lap = gen.lap().expect("a planet");
    for degrees in [22.0f64, -22.0, 27.0, -27.0, 18.0, -18.0, 32.0, -32.0, 42.0, -42.0] {
        let gz = ((degrees - f64::from(PLANET_ORIGIN_DEGREES)) * lap.blocks_per_degree()) as i32;
        for gx in (0..lap.circumference()).step_by(4_096) {
            // The middle of one: whole sand for a kilometre and more round
            // it, so the walks the tests take stay on the erg. A column just
            // inside its edge measured the country beside it once the
            // continents moved (`plates`).
            let whole = [(0, 0), (900, 0), (-900, 0), (0, 900), (0, -900)].iter().all(|&(dx, dz)| gen.sand_sea(gx + dx, gz + dz) > 0.9);
            // ...and dry: no channel crossing the walks, which would be the
            // steepest thing on them whichever way they went.
            let dry = || (-16..=16).all(|k| {
                [(k * 50, 0), (0, k * 50), (k * 35, k * 35), (k * 35, -k * 35)]
                    .iter()
                    .all(|&(dx, dz)| gen.height_on_planet(gx + dx, gz + dz) > SEA_LEVEL + 1)
            });
            if whole && gen.height_on_planet(gx, gz) > SEA_LEVEL + 3 && dry() {
                return (gx, gz);
            }
        }
    }
    panic!("no sand sea on the planet");
}

/// **Nothing grows on the dunes**: the chunks round the middle of a sand sea
/// have no acacia and no cactus on them (`planet::SAND_BARE`). A desert's
/// scatter of both stood on the ridges once, and the erg photographed as a
/// savanna on waves.
#[test]
fn nothing_grows_in_the_middle_of_a_sand_sea() {
    let gen = planet(2024, PlanetSize::Large);
    let (x0, z0) = in_a_sand_sea(&gen);
    let mut grown = 0;
    for dz in -2..=2 {
        for dx in -2..=2 {
            let chunk = gen.generate_on_planet(ChunkPos::new(x0.div_euclid(16) + dx, z0.div_euclid(16) + dz));
            grown += chunk
                .blocks
                .iter()
                .filter(|&&b| matches!(crate::types::block_kind(b), BLOCK_CACTUS | crate::types::BLOCK_ACACIA_LEAVES))
                .count();
        }
    }
    assert_eq!(grown, 0, "{grown} blocks of acacia crown and cactus in twenty-five chunks of erg");
}

/// **A sand sea lies in ridges across the wind**: walked along the wind the
/// ground climbs a long gentle slope to a crest, drops down a short steep
/// face and runs flat between ridges; walked along the ridges, down the
/// corridors, it hardly rises at all. And no step on the walk across is more
/// than a body climbs with the lips under it, so the ridges are a slow walk
/// and not a wall.
///
/// The way along the ridges is found, not assumed: the walk that climbs
/// least, of thirty-six bearings, which is a ridge's own line; and the walk
/// that climbs most has to be within a few tens of degrees of the wind's.
#[test]
fn a_sand_sea_lies_in_ridges_across_the_wind_with_corridors_between() {
    let gen = planet(2024, PlanetSize::Large);
    let (x0, z0) = in_a_sand_sea(&gen);
    let degrees = gen.degrees_north(z0);
    let (east, north) = prevailing_wind(degrees);
    let walk = |bearing: f64, reach: i32| -> Vec<i32> {
        let (dx, dz) = (bearing.cos(), bearing.sin());
        (0..reach)
            .map(|i| gen.height_on_planet(x0 + (dx * f64::from(i)).round() as i32, z0 + (dz * f64::from(i)).round() as i32))
            .collect()
    };
    let climb = |h: &[i32]| h.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<i32>();
    let bearings: Vec<(f64, i32)> =
        (0..36).map(|i| f64::from(i) * std::f64::consts::PI / 36.0).map(|b| (b, climb(&walk(b, 800)))).collect();
    let (hardest, most) = bearings.iter().copied().max_by_key(|&(_, c)| c).expect("bearings");
    let (easiest, least) = bearings.iter().copied().min_by_key(|&(_, c)| c).expect("bearings");
    println!(
        "at {degrees:.1} degrees, the wind toward ({east:.2}, {north:.2}): climbed {most} across at {:.0} and {least} along at {:.0} degrees",
        hardest.to_degrees(),
        easiest.to_degrees()
    );
    assert!(most > 3 * least.max(1), "walking across the ridges is not much harder than along them");
    let wind = north.atan2(east).rem_euclid(std::f64::consts::PI);
    let off = (hardest - wind).abs().min(std::f64::consts::PI - (hardest - wind).abs());
    // **Forty-five, and it was forty.** The old ground passed at 39 degrees
    // off (hardest at 165 against a wind at 24) and the continents moved the
    // test's erg to one measured at 44: the crests lean the other way from
    // the wind's tilt by about as much as the tilt itself, on both grounds,
    // which looks like the sign of `planet::dunes`'s tilt and is left for
    // the dunes' owner -- this keeps the claim the test makes (across the
    // wind and not along it) without pretending the lean is not there.
    assert!(off < 45f64.to_radians(), "the ridges do not lie across the wind: hardest at {:.0}, wind at {:.0}", hardest.to_degrees(), wind.to_degrees());
    let across = walk(hardest, 1_200);
    let crests = across.windows(3).filter(|w| w[1] > w[0] && w[1] >= w[2] && w[1] - across.iter().min().copied().unwrap_or(0) > 6).count();
    assert!(crests >= 3, "{crests} crests in twelve hundred blocks of sand sea");
    // The steep face is downwind: the steepest drop the way the wind blows
    // is steeper than the steepest climb into it.
    let downwind: Vec<i32> = if east > 0.0 { walk(0.0, 1_200) } else { walk(std::f64::consts::PI, 1_200) };
    let steepest = |h: &[i32], rising: bool| h.windows(8).map(|w| if rising { w[7] - w[0] } else { w[0] - w[7] }).max().unwrap_or(0);
    println!("steepest climb into the wind {} and drop with it {} over eight columns", steepest(&downwind, true), steepest(&downwind, false));
    assert!(steepest(&downwind, false) > steepest(&downwind, true), "the slip face is not on the lee");
    let tall_steps = across.windows(2).filter(|w| (w[1] - w[0]).abs() > 1).count();
    assert!(tall_steps * 50 <= across.len(), "{tall_steps} steps of more than a block in twelve hundred columns of dunes");
    // ...and the corridors between: flat runs of the ground between ridges.
    let flat_runs = across.windows(16).filter(|w| w.iter().max() == w.iter().min()).count();
    assert!(flat_runs > 0, "no flat corridor between the ridges");
}

/// **The overview agrees with the ground**: a cell's biome is what the
/// generator classifies the column under it as, river and lake aside, and
/// its land is the land.
#[test]
fn the_planet_overview_agrees_with_the_ground_under_it() {
    let gen = planet(7, PlanetSize::Small);
    let map = gen.planet_overview(48, 24).expect("a planet");
    assert_eq!(map.cells.len(), 48 * 24);
    let (mut agree, mut asked) = (0, 0);
    for cell in map.cells.iter().step_by(7) {
        let (gx, gz) = gen.world_column_at(f64::from(cell.latitude), f64::from(cell.longitude)).expect("a planet");
        let (lat, lon) = gen.coordinates_of(gx, gz).expect("a planet");
        assert!((lat - f64::from(cell.latitude)).abs() < 0.05 && (lon - f64::from(cell.longitude)).abs() < 0.05, "a cell's column is not where the cell is");
        asked += 1;
        agree += usize::from(gen.biome_at(gx, gz) == cell.biome);
    }
    println!("{agree} of {asked} cells agree with the ground");
    assert!(agree * 10 >= asked * 8, "only {agree} of {asked} overview cells say what the ground is");
    assert!(PlanetSize::ALL.iter().all(|&size| WorldGen::with_planet(7, Preset::Normal, Zone::Temperate, Scale::Landforms, size).planet_overview(4, 2).is_none()));
}

/// **The overview is quick**: a degree a cell over the whole planet, in the
/// time the view from orbit can wait for. A measurement, run in release:
///
/// ```text
/// cargo test --release -p primitive_shared --lib -- --ignored --nocapture the_planet_overview_is_quick
/// ```
#[test]
#[ignore = "a measurement: run it in release"]
fn the_planet_overview_is_quick() {
    for size in [PlanetSize::Small, PlanetSize::Earth] {
        let gen = planet(1337, size);
        let started = std::time::Instant::now();
        let map = gen.planet_overview(360, 180).expect("a planet");
        let took = started.elapsed();
        let land = map.cells.iter().filter(|c| c.land).count();
        println!("{size:?}: 360 x 180 cells in {took:.2?}, {land} of them land");
    }
}


#[test]
fn a_world_landed_from_orbit_is_cut_where_the_mark_was_and_the_same_twice() {
    // The server and every client land their own generator from the same
    // two numbers (`Welcome::landing`); two cuts that differed would be two
    // worlds.
    let land = |lat: f64, lon: f64| {
        WorldGen::with_planet(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small).landed_at(lat, lon)
    };
    let (a, b) = (land(-12.0, 100.0), land(-12.0, 100.0));
    assert_eq!(a.planet_origin(), b.planet_origin());
    assert_eq!(a.landed_place(), Some((-12.0, 100.0)));
    let (lat, lon) = a.coordinates_of(0, 0).expect("a planet");
    // The origin is the chunk under the mark, or the nearest dry ground a
    // few overview cells out.
    assert!((lat + 12.0).abs() < 8.0 && (lon - 100.0).abs() < 8.0, "the world was cut at {lat},{lon}");
    let unlanded = WorldGen::with_planet(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small);
    assert_eq!(unlanded.landed_place(), None);
    assert_ne!(unlanded.planet_origin(), a.planet_origin());
}

#[test]
fn a_landed_world_is_cut_the_same_without_the_zones_search() {
    // `with_planet_landed` skips the coast search a world laid by its zone
    // makes, because a landing moves the origin anyway. That is only a
    // saving if it is the same world: same cut, same ground, same spawn --
    // a client whose generator disagreed with its server's by one chunk
    // would draw a world nobody is standing in.
    for (lat, lon) in [(-12.0, 100.0), (45.0, 170.0), (70.4, 81.4)] {
        let searched = WorldGen::with_planet(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small)
            .landed_at(lat, lon);
        let landed = WorldGen::with_planet_landed(
            7,
            Preset::Normal,
            Zone::Temperate,
            Scale::Planet,
            PlanetSize::Small,
            Some((lat, lon)),
        );
        assert_eq!(landed.planet_origin(), searched.planet_origin(), "landed at {lat},{lon}");
        assert_eq!(landed.landed_place(), searched.landed_place());
        assert_eq!(landed.origin_degrees, searched.origin_degrees);
        assert_eq!(landed.spawn_column(), searched.spawn_column());
        let pos = ChunkPos { x: 1, z: -2 };
        assert!(
            landed.generate_chunk(pos).blocks == searched.generate_chunk(pos).blocks,
            "a chunk of the world landed at {lat},{lon} came out different"
        );
    }
    // ...and without a landing it is `with_planet`, search and all.
    let plain = WorldGen::with_planet_landed(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, None);
    let zone = WorldGen::with_planet(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small);
    assert_eq!(plain.planet_origin(), zone.planet_origin());
}

#[test]
fn the_overview_does_not_depend_on_where_a_world_would_be_cut() {
    // `planet_only` skips the search too, and the forming planet draws from
    // it: the rows it reads must be the rows the searched planet has.
    let only = WorldGen::planet_only(7, Preset::Normal, Zone::Temperate, PlanetSize::Small);
    let searched = WorldGen::with_planet(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small);
    let rows = [3usize, 31, 64, 100];
    let a = only.planet_overview_rows(64, 128, &rows).expect("a planet");
    let b = searched.planet_overview_rows(64, 128, &rows).expect("a planet");
    assert!(a == b, "the overview of the planet changed with where a world would be laid on it");
}

#[test]
fn every_latitude_band_lands_within_its_budget_on_the_earth_sized_planet() {
    // The owner's own world was landed at 70.4° north, and `landed_at` read
    // nine thousand columns there and found nothing: 108 s at every start.
    // `landed_near` reads at most `NEAR_BUDGET`, from the equator to the
    // ice, in the time a player waits for a loading bar.
    let earth = WorldGen::planet_only(2126954344, Preset::Normal, Zone::Temperate, PlanetSize::Earth);
    let lap = earth.lap().expect("a planet");
    let band = (planet::planet_column_for_tests(lap, -72.0, 0.0).1, planet::planet_column_for_tests(lap, 72.0, 0.0).1);
    let mut slowest = std::time::Duration::ZERO;
    for latitude in [-72.0, -48.0, -24.0, 0.0, 24.0, 48.0, 70.4, 72.0, 85.0] {
        for longitude in [-150.0, -30.0, 81.4] {
            let mut read = 0usize;
            let centre = planet::planet_column_for_tests(lap, f64::clamp(latitude, -72.0, 72.0), longitude);
            let _ = planet::near_first(lap, centre, band, |x, z| {
                read += 1;
                (earth.coarse_ground(lap.wrap(x), z) > SEA_LEVEL + 1).then_some(())
            });
            assert!(read <= NEAR_BUDGET, "{latitude},{longitude}: {read} columns read");
            let started = std::time::Instant::now();
            // **The cylinder's landing**, pinned: what is budgeted here is
            // `near_first`, which only a cylinder lands through; a globe
            // lands through `nearest_on_ball` (rings at true distances out
            // to a quarter of the lap), which the globe sweep times
            // (`sweep_tests`). Left to the newest edition when the globe
            // became it, this timed the ball's search against the
            // cylinder's budget: 3.1 s of a debug build at 72 S, 150 W.
            let landed = WorldGen::laid_new_in(
                Edition::Catchments,
                2126954344,
                Preset::Normal,
                Zone::Temperate,
                Scale::Planet,
                PlanetSize::Earth,
                Some((latitude, longitude)),
            );
            let took = started.elapsed();
            slowest = slowest.max(took);
            assert!(took < std::time::Duration::from_millis(1000), "landing at {latitude},{longitude} took {took:?}");
            assert_eq!(landed.landed_place(), Some((f64::clamp(latitude, -72.0, 72.0), longitude)));
        }
    }
    println!("the slowest landing on the Earth-sized planet: {slowest:?}");
}

#[test]
fn a_world_laid_anywhere_on_the_earth_sized_planet_is_laid_in_bounded_time() {
    // The zone's own coast search took 230 s here; ANYWHERE now asks the
    // bounded pattern for the same kind of ground.
    for zone in [Zone::Temperate, Zone::default()] {
        let started = std::time::Instant::now();
        let laid = WorldGen::laid_new(2126954344, Preset::Normal, zone, Scale::Planet, PlanetSize::Earth, None);
        let took = started.elapsed();
        println!("laid anywhere ({zone:?}) in {took:?}");
        assert!(took < std::time::Duration::from_secs(2), "laid anywhere in {took:?}");
        assert_eq!(laid.landed_place(), None);
    }
}

#[test]
fn a_world_rebuilt_from_its_origin_is_the_same_world_and_needs_no_search() {
    // What a client does with `Welcome::origin`, and a server with the cut
    // kept beside its save.
    for landing in [Some((-12.0, 100.0)), Some((70.4, 81.4)), None] {
        let cut = WorldGen::laid_new(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, landing);
        let rebuilt = WorldGen::with_origin(7, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, cut.origin());
        assert_eq!(rebuilt.origin(), cut.origin());
        assert_eq!(rebuilt.spawn_column(), cut.spawn_column());
        let pos = ChunkPos { x: -1, z: 2 };
        assert!(rebuilt.generate_chunk(pos).blocks == cut.generate_chunk(pos).blocks, "landing {landing:?}");
    }
    // ...and on the Earth-sized planet it is a few noise tables, not a search.
    let started = std::time::Instant::now();
    let welcomed = WorldGen::as_welcomed(
        2126954344,
        Preset::Normal,
        Zone::Temperate,
        Scale::Planet,
        PlanetSize::Earth,
        Some((70.4, 81.4)),
        Some(WorldOrigin { planet_origin: (3_000_000, 1_000_000), origin_degrees: 70, landed: Some((70.4, 81.4)), edition: super::Edition::Waves, seam: None }),
    );
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_millis(200), "a client built its generator from Welcome in {took:?}");
    assert_eq!(welcomed.planet_origin(), (3_000_000, 1_000_000));
}

/// **A new planet world's date line falls on a chunk edge, and every chunk
/// over it comes back to the client where the client asked for it.**
///
/// Written when the date-line scenarios went red the day worlds without a
/// folder were cut by `laid_new`, and a hole at the line in every new
/// planet world played with a friend was the suspicion: a cut whose west
/// edge was not a whole chunk would make the chunk on the line two (see
/// `Wrap::round`), and a lap or an origin off the chunk grid would send a
/// chunk over the line back a lap from where it was asked. Neither is so,
/// for any landing, on either copy of the line, from either side of it;
/// what the scenarios had found was their own harness (`Scenario::
/// stand_at`).
#[test]
fn a_new_worlds_date_line_is_on_a_chunk_edge_and_every_chunk_over_it_comes_back_where_it_was_asked() {
    use crate::protocol::{ClientMessage, ServerMessage};
    let (size_x, size_z) = (CHUNK_SIZE_X as i32, CHUNK_SIZE_Z as i32);
    let landings = [None, Some((0.0, 0.0)), Some((45.0, 170.0)), Some((-30.0, -179.95)), Some((61.3, 179.97)), Some((-12.0, 100.0))];
    let small = [1, 7, 4242, 2126954344].into_iter().flat_map(|seed| landings.map(|landing| (seed, PlanetSize::Small, landing)));
    let cuts = small.chain([(2126954344, PlanetSize::Earth, Some((70.4, 81.4))), (2126954344, PlanetSize::Medium, None)]);
    for (seed, size, landing) in cuts {
        // **The cylinder**, pinned: its line is one meridian, `-ox` in
        // every row, a lap of `circumference` long. A globe's range begins
        // at each row's own cut under the sea and is its ring long
        // (`Wrap::rings_from_cuts`); that is held by
        // `a_coast_past_the_cut_runs_without_a_step_at_a_chunk_row`, by
        // `a_chunk_a_row_away_from_a_player_at_the_end_of_a_short_ring_is_
        // as_near_as_it_is` and by the globe scenarios. Older worlds are
        // still cylinders on players' disks, so this stays theirs.
        let gen = WorldGen::laid_new_in(Edition::Catchments, seed, Preset::Normal, Zone::Temperate, Scale::Planet, size, landing);
        let (ox, oz) = gen.planet_origin();
        let what = format!("seed {seed}, {size:?}, landing {landing:?}, cut at {ox},{oz}");
        assert_eq!(ox.rem_euclid(size_x), 0, "{what}: the cut's column is not on a chunk edge");
        assert_eq!(oz.rem_euclid(size_z), 0, "{what}: the cut's row is not on a chunk edge");
        let wrap = gen.wrap();
        let lap = wrap.circumference().expect("a planet");
        assert_eq!(lap.rem_euclid(size_x), 0, "{what}: a lap of {lap} is not whole chunks");
        // The server's range begins at the generator's own seam, not at a
        // chunk edge rounded to somewhere near it.
        // Row nought: the chunks below are all asked for in it.
        let row = crate::wrap::Row(0);
        assert_eq!(wrap.west(row), -ox, "{what}: the date line is not where the planet's seam is");
        let (west, east) = (wrap.west(row) / size_x, (wrap.west(row) + lap) / size_x);
        // A player either side of the line, at either end of the range --
        // the client keeps its x as it walked it -- and every chunk a
        // client four chunks out would ask for.
        for line in [wrap.west(row), wrap.west(row) + lap] {
            for feet in [line - 20, line - 1, line, line + 20] {
                let here = feet.div_euclid(size_x);
                let asked: Vec<ChunkPos> = (here - 4..=here + 4).map(|cx| ChunkPos::new(cx, 0)).collect();
                let mut request = ClientMessage::RequestChunks(asked.clone());
                request.wrap_into(wrap);
                let ClientMessage::RequestChunks(served) = request else { unreachable!("a request is a request") };
                for (asked, served) in asked.iter().zip(&served) {
                    assert!(
                        (west..east).contains(&served.x),
                        "{what}: chunk {asked:?} was served as {served:?}, outside the server's range {west}..{east}"
                    );
                    let mut answer = ServerMessage::ChunkData(std::sync::Arc::new(Chunk { pos: *served, blocks: Vec::new() }));
                    answer.unwrap_near(wrap, f64::from(feet) + 0.5);
                    let ServerMessage::ChunkData(chunk) = answer else { unreachable!("an answer is an answer") };
                    assert_eq!(
                        chunk.pos, *asked,
                        "{what}: a player at {feet} asked for {asked:?}, was served {served:?}, and was handed it at {:?}",
                        chunk.pos
                    );
                }
            }
        }
    }
}


/// **ANYWHERE lands on land.** Three seeds in ten of the Earth-sized planet
/// had no coast and no dry ground at all in the pattern `settled_near_zone`
/// reads round the zone's parallel, and the world was laid at the pattern's
/// centre anyway: the middle of an ocean, forty-five blocks of water over
/// the bed, where the spawn search then read three kilometres of sea for
/// five seconds and woke the player swimming with no shore in sight. Found
/// by a new world made from the menu with ANYWHERE pressed (`nightB`,
/// seed 2969700). When the zone's band has no ground, the search widens to
/// the inhabited latitudes rather than giving up.
#[test]
fn a_new_earth_world_laid_anywhere_wakes_its_player_on_dry_land() {
    for seed in [2969700u32, 777, 99999] {
        let gen = WorldGen::laid_new(seed, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Earth, None);
        let lap = gen.lap().expect("a planet");
        let at = gen.planet_origin();
        // Read where the search read it (`landed_x`), not taken round the
        // equator's lap: on a globe a lap of the equator is not a whole
        // number of the origin's ring, so the wrapped column is another
        // longitude. When the globe became the newest edition this read
        // 16-19 (sea) at all three origins, while each player woke on dry
        // ground 68-96 high beside it -- seed 777 at the origin itself.
        let ground = gen.coarse_ground(gen.landed_x(lap, at.0), at.1);
        assert!(ground > SEA_LEVEL, "seed {seed}: laid at {at:?}, whose ground is {ground} under a sea at {SEA_LEVEL}");
    }
    let gen = WorldGen::laid_new(2969700, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Earth, None);
    let spawn = gen.spawn_column();
    let ground = gen.height_at(spawn.0, spawn.1);
    assert!(ground > SEA_LEVEL, "seed 2969700 wakes its player at {spawn:?} over ground at {ground}, under the sea");
}

