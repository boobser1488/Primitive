use super::*;

#[test]
fn a_place_is_picked_exactly_where_it_is_drawn() {
    let disc = Disc { cx: -0.4, cy: 0.1, r: 0.7 };
    for view in [View::default(), View { longitude: 130.0, latitude: -50.0, zoom: 1.0 }, View { longitude: -179.0, latitude: 85.0, zoom: 1.0 }] {
        for latitude in (-85..=85).step_by(10) {
            for longitude in (-180..180).step_by(15) {
                let (lat, lon) = (latitude as f32, longitude as f32);
                let Some((at, facing)) = project(disc, view, lat, lon) else { continue };
                if facing < 0.05 {
                    continue;
                }
                let (back_lat, back_lon) = pick(disc, view, at).expect("a drawn place is on the globe");
                assert!((back_lat - lat).abs() < 0.01, "{view:?}: drew {lat},{lon} and picked {back_lat},{back_lon}");
                let dl = wrap_degrees(back_lon - lon).abs();
                assert!(dl < 0.05 || lat.abs() > 84.0, "{view:?}: drew {lat},{lon} and picked {back_lat},{back_lon}");
            }
        }
    }
}

#[test]
fn the_far_side_of_the_planet_cannot_be_picked_through_it() {
    let disc = Disc { cx: 0.0, cy: 0.0, r: 0.5 };
    let view = View { longitude: 0.0, latitude: 0.0, zoom: 1.0 };
    assert!(project(disc, view, 0.0, 180.0).is_none());
    assert!(pick(disc, view, (0.6, 0.0)).is_none(), "off the disc is off the globe");
    assert_eq!(pick(disc, view, (0.0, 0.0)).map(|(a, b)| (a.round(), b.round())), Some((0.0, 0.0)));
}

#[test]
fn the_rows_are_read_coarse_first_and_every_row_once() {
    let order = reveal_order(ROWS);
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..ROWS).collect::<Vec<_>>());
    // The first eighth of the rows is spread over the whole planet, not
    // bunched at the north pole.
    let first: Vec<usize> = order[..ROWS / 8].to_vec();
    assert!(first.iter().any(|&r| r > ROWS * 3 / 4) && first.iter().any(|&r| r < ROWS / 4));
}

/// The colour each cell of the grid is drawn, before light and cloud.
fn ground(orbit: &Orbit) -> Vec<[f32; 3]> {
    (0..ROWS * COLUMNS)
        .map(|i| {
            let latitude = 90.0 - ((i / COLUMNS) as f32 + 0.5) * 180.0 / ROWS as f32;
            let longitude = -180.0 + ((i % COLUMNS) as f32 + 0.5) * 360.0 / COLUMNS as f32;
            orbit.ground_colour(latitude, longitude)
        })
        .collect()
}

fn a_small_planet() -> primitive_shared::worldgen::PlanetMap {
    WorldGen::with_planet(1337, Preset::Normal, Zone::Temperate, primitive_shared::worldgen::Scale::Planet, PlanetSize::Small)
        .planet_overview(COLUMNS, ROWS)
        .expect("a planet")
}

/// **Before a single row is read the planet is a sea under cloud.** It
/// was `[0.10, 0.07, 0.09]`, the dark of a world cooling, and under the
/// air and the clouds the owner saw "a brown ball" -- for the first
/// seconds of every planet on a phone.
#[test]
fn a_planet_not_read_yet_is_a_sea_under_cloud_not_a_brown_ball() {
    let orbit = Orbit::empty(0, PlanetSize::Earth);
    for [r, g, b] in ground(&orbit) {
        assert!(b > 1.5 * r && b > g, "an unread place is drawn {:?}, not the sea", [r, g, b]);
    }
    assert_eq!(orbit.haze_at(0.0), 1.0, "nothing read is under the forming's thickest cloud");
}

/// **A planet part read is drawn as coarse across as it is down.** The
/// rows not read were each the nearest read row cell for cell: a fine
/// row stretched sixteen rows tall, so the colour changed every few
/// cells across and almost never down, and every slanted coast came
/// out a comb of vertical bars -- "a mess", the owner said. Measured as
/// how often two neighbours differ across against down; the finished
/// planet itself is about even, and the old smear was ten times or more.
///
/// And the land is where the land is at every stage: the share of the
/// grid drawn as land stays near the finished planet's, and what is
/// drawn as sea is blue.
#[test]
fn a_forming_planet_is_drawn_as_coarse_across_as_down_with_its_land_in_place() {
    let map = a_small_planet();
    let land_share = |orbit: &Orbit| {
        let mut land = 0;
        let mut all = 0;
        for row in ROWS / 8..ROWS * 7 / 8 {
            let latitude = 90.0 - (row as f32 + 0.5) * 180.0 / ROWS as f32;
            for column in 0..COLUMNS {
                let longitude = -180.0 + (column as f32 + 0.5) * 360.0 / COLUMNS as f32;
                all += 1;
                land += usize::from(orbit.cell_at(latitude, longitude).is_some_and(|c| c.land));
            }
        }
        land as f32 / all as f32
    };
    let formed = land_share(&Orbit::part_formed(0, PlanetSize::Small, &map, ROWS));
    for rows in [ROWS / 16, ROWS / 8, ROWS / 4, ROWS / 2] {
        let orbit = Orbit::part_formed(0, PlanetSize::Small, &map, rows);
        let colours = ground(&orbit);
        let (mut across, mut down) = (0usize, 0usize);
        for row in ROWS / 8..ROWS * 7 / 8 {
            for column in 0..COLUMNS {
                let here = colours[row * COLUMNS + column];
                across += usize::from(here != colours[row * COLUMNS + (column + 1) % COLUMNS]);
                down += usize::from(here != colours[(row + 1) * COLUMNS + column]);
            }
        }
        assert!(
            across as f32 <= 2.0 * down.max(1) as f32,
            "{rows} rows read: the colour changes {across} times across and {down} times down -- \
             rows stretched into vertical bars"
        );
        let share = land_share(&orbit);
        assert!(
            (share - formed).abs() < 0.08,
            "{rows} rows read: {share:.2} of the planet drawn as land, against {formed:.2} formed"
        );
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let latitude = 90.0 - (row as f32 + 0.5) * 180.0 / ROWS as f32;
                let longitude = -180.0 + (column as f32 + 0.5) * 360.0 / COLUMNS as f32;
                let cell = orbit.cell_at(latitude, longitude).expect("every row stands for some read row");
                if !cell.land && cell.biome == Biome::Ocean {
                    let [r, g, b] = biome_colour(cell);
                    assert!(b > r && b > g, "{rows} rows read: a sea drawn {:?}", [r, g, b]);
                }
            }
        }
    }
}

/// **The finished globe is the overview, cell for cell, in the shared
/// palette**: the mosaic is a picture of the forming and nothing of it
/// may be left once every row is read.
#[test]
fn the_formed_globe_is_every_cell_in_the_overview_palette() {
    let map = a_small_planet();
    let orbit = Orbit::part_formed(0, PlanetSize::Small, &map, ROWS);
    let colours = ground(&orbit);
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let [r, g, b] = primitive_shared::worldgen::overview_colour(map.at(column, row));
            let wanted = [f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0];
            assert_eq!(colours[row * COLUMNS + column], wanted, "row {row}, column {column}");
        }
        assert_eq!(orbit.haze[row], 0.0, "row {row} is still hazed over when formed");
    }
}

#[test]
fn a_drag_turns_the_globe_and_a_still_press_picks() {
    let mut orbit = Orbit::empty(0, PlanetSize::Small);
    orbit.area = Rect::new(-1.0, -1.0, 1.0, 1.0);
    orbit.view = View { longitude: 0.0, latitude: 0.0, zoom: 1.0 };
    assert!(orbit.press((0.0, 0.0), None));
    orbit.release();
    let picked = orbit.picked.expect("a still press is a tap");
    assert!(picked.0.abs() < 0.5 && picked.1.abs() < 0.5);
    orbit.picked = None;
    assert!(orbit.press((0.0, 0.0), None));
    orbit.drag((0.2, 0.0));
    orbit.release();
    assert!(orbit.picked.is_none(), "a drag is not a tap");
    assert!(orbit.view.longitude < -5.0, "dragging right brings the west round: {:?}", orbit.view);
}

#[test]
fn a_pinch_comes_closer_and_never_past_the_limit() {
    use crate::platform::TouchPhase;
    let mut orbit = Orbit::empty(0, PlanetSize::Small);
    orbit.area = Rect::new(-1.0, -1.0, 1.0, 1.0);
    assert!(orbit.touch(1, TouchPhase::Started, (-0.1, 0.0)));
    assert!(orbit.touch(2, TouchPhase::Started, (0.1, 0.0)));
    orbit.touch(2, TouchPhase::Moved, (0.3, 0.0));
    assert!(orbit.view.zoom > 1.5, "{:?}", orbit.view);
    orbit.touch(2, TouchPhase::Moved, (5.0, 0.0));
    assert!(orbit.view.zoom <= MOST_ZOOM);
    orbit.touch(2, TouchPhase::Ended, (5.0, 0.0));
    orbit.touch(1, TouchPhase::Ended, (-0.1, 0.0));
    assert!(orbit.picked.is_none(), "a pinch is never a tap");
    assert!(orbit.fingers.is_empty() && orbit.hold.is_none());
}

#[test]
fn the_walk_from_the_equator_is_reckoned_from_the_planet() {
    // A small planet is 65 536 blocks round: forty-five degrees is a
    // eighth of that, 8192 blocks, which at 4.3 a second is half an hour.
    let (degrees, walk) = from_the_equator(45.0, PlanetSize::Small, Language::English);
    assert!(degrees.contains("45") && degrees.contains("north"), "{degrees}");
    assert_eq!(walk.as_deref(), Some("that is under an hour on foot"));
    let (degrees, walk) = from_the_equator(-45.0, PlanetSize::Earth, Language::English);
    assert!(degrees.contains("south") && walk.as_deref().is_some_and(|w| w.contains("days")), "{degrees}");
    // The medium planet: 524 288 blocks round, so fifteen degrees is
    // 21 845 blocks, an hour and twenty-five minutes -- one hour.
    let (_, walk) = from_the_equator(15.0, PlanetSize::Medium, Language::English);
    assert_eq!(walk.as_deref(), Some("that is 1 hour on foot"));
    let (_, walk) = from_the_equator(15.0, PlanetSize::Medium, Language::Russian);
    assert_eq!(walk.as_deref(), Some("это 1 час пешком"));
    // Every size at fifteen and sixty degrees, reckoned by hand from the
    // circumferences (65 536, 524 288, 4 194 304 and 40 075 000 blocks)
    // at 4.3 blocks a second.
    for (size, latitude, wanted) in [
        (PlanetSize::Small, 15.0, "that is under an hour on foot"),
        (PlanetSize::Small, 60.0, "that is under an hour on foot"),
        (PlanetSize::Medium, 15.0, "that is 1 hour on foot"),
        (PlanetSize::Medium, 60.0, "that is 6 hours on foot"),
        (PlanetSize::Large, 15.0, "that is 11 hours on foot"),
        (PlanetSize::Large, 60.0, "that is 2 days on foot"),
        (PlanetSize::Earth, 15.0, "that is 4 days on foot"),
        (PlanetSize::Earth, 60.0, "that is 18 days on foot"),
    ] {
        let (_, walk) = from_the_equator(latitude, size, Language::English);
        assert_eq!(walk.as_deref(), Some(wanted), "{size:?} at {latitude}");
    }
    let (_, walk) = from_the_equator(15.0, PlanetSize::Earth, Language::Russian);
    assert_eq!(walk.as_deref(), Some("это 4 дня пешком"));
    let (_, walk) = from_the_equator(40.0, PlanetSize::Medium, Language::Russian);
    assert!(walk.as_deref().is_some_and(|w| w.contains("4 часа")), "{walk:?}");
}

/// **On a globe, a tap lands on the ground the globe drew there, and the
/// globe is the ball.** Three things, one planet (seed 1, Small, the
/// `Globe` edition), because the seam is a second or more to find and is
/// found once:
///
/// * a place picked off the screen is a world column whose own latitude
///   and longitude are that place, to a block -- at the equator and at
///   seventy degrees, where a ring is a third of the equator and a column
///   read as the equator's lap would be two thousand blocks off;
/// * twenty degrees of longitude at sixty degrees north is half the
///   columns it is at the equator: the parallels the globe draws short
///   are short underfoot;
/// * every cell the seam runs under, between the caps, is drawn as sea:
///   the one cut in the world is not a line on the globe.
#[test]
fn the_orbit_globe_picks_the_column_it_draws() {
    use primitive_shared::worldgen::Edition;
    use primitive_shared::wrap::Row;
    let seed = 1;
    let gen = WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(Edition::Globe);
    let map = gen.planet_overview(COLUMNS, ROWS).expect("a planet");
    let orbit = Orbit::from_map(0, seed, PlanetSize::Small, &map);
    let disc = Disc { cx: 0.0, cy: 0.0, r: 0.8 };
    let ring = |z: i32| f64::from(gen.wrap().ring(Row::of_block(z)).expect("a planet"));
    for view in [View { longitude: 0.0, latitude: 0.0, zoom: 1.0 }, View { longitude: 120.0, latitude: 70.0, zoom: 1.0 }] {
        for at in [(0.0, 0.0), (0.31, -0.22), (-0.4, 0.37), (0.05, 0.6)] {
            let (latitude, longitude) = pick(disc, view, at).expect("on the disc");
            let drawn = orbit.cell_at(latitude, longitude).expect("a read planet");
            assert!((drawn.latitude - latitude).abs() <= 180.0 / ROWS as f32 && wrap_degrees(drawn.longitude - longitude).abs() <= 360.0 / COLUMNS as f32);
            let (x, z) = gen.world_column_at(f64::from(latitude), f64::from(longitude)).expect("a planet");
            let (back_lat, back_lon) = gen.coordinates_of(x, z).expect("a planet");
            let block = 360.0 / ring(z);
            assert!(
                (back_lat - f64::from(latitude)).abs() < 2.0 * 360.0 / f64::from(PlanetSize::Small.circumference()),
                "{view:?} {at:?}: picked latitude {latitude}, the column is at {back_lat}"
            );
            assert!(
                f64::from(wrap_degrees((back_lon - f64::from(longitude)) as f32)).abs() < 2.0 * block,
                "{view:?} {at:?}: picked longitude {longitude} at {latitude}, the column is at {back_lon} -- {} blocks of its ring off",
                (back_lon - f64::from(longitude)) / block
            );
        }
    }
    let columns = |latitude: f64| {
        let (xa, z) = gen.world_column_at(latitude, 10.0).expect("a planet");
        let (xb, _) = gen.world_column_at(latitude, 30.0).expect("a planet");
        f64::from(xb - xa).rem_euclid(ring(z))
    };
    let (equator, sixty) = (columns(0.0), columns(60.0));
    assert!((sixty / equator - 0.5).abs() < 0.02, "twenty degrees is {equator} columns at the equator and {sixty} at sixty north");
    let seam = gen.seam().expect("a globe has a seam");
    for row in 0..ROWS {
        let latitude = 90.0 - (row as f32 + 0.5) * 180.0 / ROWS as f32;
        if latitude.abs() > 70.0 {
            continue;
        }
        let longitude = (seam.longitude_at(f64::from(latitude)) * 360.0 - 180.0) as f32;
        let cell = orbit.cell_at(latitude, longitude).expect("a read planet");
        assert!(!cell.land || cell.biome == Biome::IceSheet, "the seam runs under land at {latitude},{longitude}: {:?}", cell.biome);
    }
}

/// **A kept overview reads back to the bit, and only for its own planet**:
/// every cell and the great rivers' field as they were written, and nothing
/// at all for another seed, a torn file or a file of another build -- which
/// is a planet read again, never another planet's picture. See `kept`.
#[test]
fn a_kept_overview_reads_back_exactly_and_never_for_another_planet() {
    let cells: Vec<PlanetCell> = (0..ROWS * COLUMNS)
        .map(|i| PlanetCell {
            latitude: 90.0 - ((i / COLUMNS) as f32 + 0.5) * 180.0 / ROWS as f32,
            longitude: -180.0 + ((i % COLUMNS) as f32 + 0.5) * 360.0 / COLUMNS as f32,
            height: (i % 300) as i32 - 40,
            land: i % 3 == 0,
            biome: Biome::ALL[i % Biome::ALL.len()],
            temperature: (i % 101) as f32 / 100.0,
            rainfall: (i % 37) as f32 / 36.0,
            rocky: i % 7 == 0,
        })
        .collect();
    let rivers: Vec<f32> = (0..ROWS * COLUMNS).map(|i| if i % 5 == 0 { f32::NAN } else { i as f32 * 1e-4 - 0.5 }).collect();
    let key = kept::key(7, Preset::Normal, Zone::Temperate, PlanetSize::Small, Edition::Globe);
    let bytes = kept::encode(&key, &kept::Kept { cells: cells.clone(), rivers: rivers.clone(), river_top: 23 });
    let back = kept::decode(&bytes, &key).expect("the overview reads back");
    assert_eq!(back.cells, cells);
    assert_eq!(back.river_top, 23);
    assert!(back.rivers.iter().zip(&rivers).all(|(a, b)| a.to_bits() == b.to_bits()), "the rivers' field moved");
    let other = kept::key(8, Preset::Normal, Zone::Temperate, PlanetSize::Small, Edition::Globe);
    assert!(kept::decode(&bytes, &other).is_none(), "another seed's planet was read from this file");
    assert!(kept::decode(&bytes[..bytes.len() - 1], &key).is_none(), "a torn file was read");
}

/// **The view from orbit is read once and then read back**: a world's
/// overview, read whole the first time, is in the world's folder after,
/// and the next look at the planet forms from the file as the same planet.
#[test]
fn a_worlds_overview_is_kept_in_its_folder_and_read_back_the_same() {
    let folder = std::env::temp_dir().join(format!("primitive-orbit-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let formed = |orbit: &mut Orbit| {
        let started = std::time::Instant::now();
        while !orbit.is_formed() {
            assert!(started.elapsed() < std::time::Duration::from_secs(300), "the planet never formed");
            orbit.tick(0.0);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        started.elapsed()
    };
    let open = || Orbit::kept_in(0, 7, Preset::Normal, Zone::Temperate, PlanetSize::Small, Edition::Globe, Some(folder.clone()));
    let mut first = open();
    formed(&mut first);
    assert!(folder.join(kept::FILE).is_file(), "the overview was not kept");
    let mut again = open();
    let read_back = formed(&mut again);
    assert_eq!(again.cells, first.cells, "the kept planet is another planet");
    assert_eq!(again.labels.len(), first.labels.len());
    assert!(read_back < std::time::Duration::from_secs(10), "the kept overview was read again from the planet: {read_back:?}");
    let _ = std::fs::remove_dir_all(&folder);
}
