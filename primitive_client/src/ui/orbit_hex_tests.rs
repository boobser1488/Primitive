use super::*;
use crate::ui::orbit::{project, Orbit, PlanetStyle, MOST_ZOOM};
use primitive_shared::worldgen::{PlanetMap, PlanetSize, Preset, Scale, WorldGen, Zone};

fn a_small_planet() -> PlanetMap {
    WorldGen::with_planet(1337, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small)
        .planet_overview(COLUMNS, ROWS)
        .expect("a planet")
}

fn hexes_of(map: &PlanetMap) -> Orbit {
    let mut orbit = Orbit::from_map(0, 1337, PlanetSize::Small, map);
    orbit.style = PlanetStyle::Hexes;
    orbit
}

#[test]
fn the_honeycomb_is_a_thousand_hexagons_and_twelve_pentagons() {
    let g = grid();
    assert_eq!(g.centres.len(), CELLS);
    let pentagons = g.corners.iter().filter(|c| c.len() == 5).count();
    let hexagons = g.corners.iter().filter(|c| c.len() == 6).count();
    assert_eq!((pentagons, hexagons), (12, CELLS - 12));
    for (cell, n) in g.neighbours.iter().enumerate() {
        assert_eq!(n.len(), g.corners[cell].len(), "cell {cell} has as many neighbours as corners");
    }
    // A pentagon on each pole.
    assert!((g.centres[g.cell_of(90.0, 0.0)][1] - 1.0).abs() < 1e-4);
    assert!((g.centres[g.cell_of(-90.0, 0.0)][1] + 1.0).abs() < 1e-4);
}

#[test]
fn the_walk_finds_the_nearest_middle_wherever_it_starts() {
    let g = grid();
    let mut state = 0x1234_5678_u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32
    };
    for _ in 0..5000 {
        let p = draw::normalise([next() * 2.0 - 1.0, next() * 2.0 - 1.0, next() * 2.0 - 1.0]);
        let walked = g.nearest(p);
        let asked = (0..CELLS).max_by(|&a, &b| dot(g.centres[a], p).total_cmp(&dot(g.centres[b], p))).unwrap();
        assert!(
            walked == asked || (dot(g.centres[walked], p) - dot(g.centres[asked], p)).abs() < 1e-6,
            "{p:?}: the walk stopped at {walked}, the nearest is {asked}"
        );
    }
}

/// From interface units to the middle of the window pixel they fall in,
/// and back: what a click on that pixel arrives as.
fn on_a_pixel((x, y): (f32, f32), (w, h): (u32, u32)) -> (f32, f32) {
    let aspect = w as f32 / h as f32;
    let px = ((x / aspect + 1.0) * 0.5 * w as f32).floor() + 0.5;
    let py = ((1.0 - (y + 1.0) * 0.5) * h as f32).floor() + 0.5;
    ((px / w as f32 * 2.0 - 1.0) * aspect, 1.0 - py / h as f32 * 2.0)
}

/// **A click on the pixel a hexagon's middle is drawn on picks that
/// hexagon**, on a desktop window, a phone held either way and a small
/// window, turned and closer: the hit test is the drawing backwards.
#[test]
fn a_click_on_the_middle_of_a_hexagon_picks_that_hexagon_at_every_window_size() {
    let map = a_small_planet();
    let g = grid();
    for window in [(1280u32, 720u32), (2712, 1220), (1220, 2712), (640, 480)] {
        let aspect = window.0 as f32 / window.1 as f32;
        for view in [
            View { longitude: 20.0, latitude: 25.0, zoom: 1.0 },
            View { longitude: -150.0, latitude: -60.0, zoom: 1.0 },
            View { longitude: 75.0, latitude: 5.0, zoom: 2.5 },
        ] {
            let mut orbit = hexes_of(&map);
            orbit.area = Rect::new(-aspect, -1.0, aspect * 0.3, 1.0);
            orbit.view = view;
            let disc = Disc::in_area(orbit.area, view.zoom);
            let mut tried = 0;
            for cell in 0..CELLS {
                let (latitude, longitude) = g.place_of(cell);
                let Some((at, facing)) = project(disc, view, latitude, longitude) else { continue };
                if facing < 0.15 || !orbit.area.contains(at.0, at.1) {
                    continue;
                }
                orbit.picked = None;
                orbit.tap(on_a_pixel(at, window));
                assert_eq!(orbit.picked_hex(), Some(cell), "{window:?} {view:?}: the middle of {cell} picked another");
                tried += 1;
            }
            assert!(tried > 40, "{window:?} {view:?}: only {tried} hexagons were in view");
        }
    }
}

/// **And a click anywhere inside the drawn outline**, three-quarters of the
/// way out to each corner as it is drawn, picks it too: not only the middle
/// is the cell.
#[test]
fn a_click_anywhere_in_a_drawn_hexagon_picks_it() {
    let map = a_small_planet();
    let g = grid();
    let mut orbit = hexes_of(&map);
    orbit.area = Rect::new(-1.2, -1.0, 0.8, 1.0);
    orbit.view = View { longitude: -40.0, latitude: 35.0, zoom: 1.6 };
    let disc = Disc::in_area(orbit.area, orbit.view.zoom);
    for cell in 0..CELLS {
        let centre = to_eye(orbit.view, g.centres[cell]);
        if centre[2] < 0.3 {
            continue;
        }
        let middle = draw::on_glass(disc, centre);
        for &corner in &g.corners[cell] {
            let e = to_eye(orbit.view, corner);
            let drawn = draw::on_glass(disc, e);
            let at = (middle.0 + (drawn.0 - middle.0) * 0.75, middle.1 + (drawn.1 - middle.1) * 0.75);
            if !orbit.area.contains(at.0, at.1) {
                continue;
            }
            orbit.tap(at);
            assert_eq!(orbit.picked_hex(), Some(cell), "a point inside {cell} as drawn picked another");
        }
    }
}

/// **A hexagon of land picked puts the mark on its own ground**: on land,
/// of the biome the panel names, inside the hexagon -- so LAND is offered
/// for every hexagon drawn as land and lands the player on what was
/// described.
#[test]
fn a_hexagon_of_land_puts_the_mark_on_its_own_ground() {
    let map = a_small_planet();
    let orbit = hexes_of(&map);
    let g = grid();
    let mut land = 0;
    for cell in 0..CELLS {
        let summary = orbit.hexes[cell];
        let facts = summary.facts.expect("a formed planet has every hexagon read");
        match summary.place {
            Some((latitude, longitude)) => {
                assert!(facts.land, "hexagon {cell} offers a landing and is sea");
                let under = orbit.cell_at(latitude, longitude).expect("a formed cell");
                assert!(under.land && under.biome == facts.biome, "hexagon {cell}: the mark is not on its ground");
                assert_eq!(g.cell_of(latitude, longitude), cell, "hexagon {cell}: the mark is outside it");
                let picked = orbit.facts_at(latitude, longitude).expect("facts");
                assert!(picked.land && picked.biome == facts.biome);
                land += 1;
            }
            None => assert!(!facts.land, "hexagon {cell} is land with nowhere to land"),
        }
    }
    assert!(land > 50, "a planet with continents has land hexagons: {land}");
}

/// **One seed is one planet in every style.** A hexagon is land where the
/// pixels under it mostly are, the smooth globe at a cell's middle is that
/// cell's colour, and every piece of the chart's coast runs between land
/// and sea.
#[test]
fn one_seed_draws_one_planet_in_every_style() {
    let map = a_small_planet();
    let orbit = hexes_of(&map);
    let g = grid();
    let mut land_cells = vec![0u32; CELLS];
    let mut all_cells = vec![0u32; CELLS];
    for (i, cell) in map.cells.iter().enumerate() {
        let h = g.cell_hex[i] as usize;
        all_cells[h] += 1;
        land_cells[h] += u32::from(cell.land);
    }
    for h in 0..CELLS {
        let facts = orbit.hexes[h].facts.unwrap();
        assert_eq!(facts.land, land_cells[h] * 5 >= all_cells[h] * 2 && land_cells[h] > 0, "hexagon {h}");
    }
    // The smooth globe in the middle of a stretch of one ground -- five
    // cells either way the same colour -- is that ground's colour.
    let mut checked = 0;
    for row in 3..ROWS - 3 {
        for column in 0..COLUMNS {
            let cell = map.at(column, row);
            let want = biome_colour(cell);
            let alike = (0..5).all(|dr| {
                (0..5).all(|dc| biome_colour(map.at((column + COLUMNS + dc - 2) % COLUMNS, row + dr - 2)) == want)
            });
            if !alike {
                continue;
            }
            let (colour, _) = orbit.sample(cell.latitude, cell.longitude);
            for k in 0..3 {
                assert!((colour[k] - want[k]).abs() < 1e-4, "{row},{column}: smooth {colour:?} against {want:?}");
            }
            checked += 1;
        }
    }
    assert!(checked > 100, "only {checked} stretches of one ground");
    assert!(!orbit.coast.is_empty(), "a planet with continents has coasts on the chart");
}

/// **One cell of land in a sea is a diamond of four pieces of coast round
/// it**, and the sea's reach counts out from it a cell a step: the chart's
/// tracing, on a planet small enough to reason about.
#[test]
fn one_cell_of_land_is_ringed_by_four_pieces_of_coast() {
    let (row, column) = (60usize, 100usize);
    let cells: Vec<PlanetCell> = (0..ROWS * COLUMNS)
        .map(|i| PlanetCell {
            latitude: 90.0 - ((i / COLUMNS) as f32 + 0.5) * 180.0 / ROWS as f32,
            longitude: -180.0 + ((i % COLUMNS) as f32 + 0.5) * 360.0 / COLUMNS as f32,
            height: primitive_shared::worldgen::SEA_LEVEL + if i == row * COLUMNS + column { 10 } else { -30 },
            land: i == row * COLUMNS + column,
            biome: if i == row * COLUMNS + column { Biome::Plains } else { Biome::Ocean },
            temperature: 0.5,
            rainfall: 0.5,
            rocky: false,
        })
        .collect();
    let map = PlanetMap { columns: COLUMNS, rows: ROWS, cells };
    let orbit = Orbit::from_map(0, 1, PlanetSize::Small, &map);
    assert_eq!(orbit.coast.len(), 4, "{:?}", orbit.coast);
    let middle = on_sphere(map.cells[row * COLUMNS + column].latitude, map.cells[row * COLUMNS + column].longitude);
    let cell = (180.0 / ROWS as f32).to_radians();
    for [a, b] in &orbit.coast {
        for q in [a, b] {
            let apart = dot(*q, middle).clamp(-1.0, 1.0).acos();
            assert!(apart < cell * 0.8, "a piece of the coast is {apart} rad from its island");
        }
    }
    assert_eq!(orbit.sea_reach[row * COLUMNS + column], 0);
    assert_eq!(orbit.sea_reach[row * COLUMNS + column + 1], 1);
    assert_eq!(orbit.sea_reach[(row + 3) * COLUMNS + column], 3);
}

/// Every vertex every style lays down, for a picture in `area`.
fn painted(orbit: &Orbit, area: Rect, zoom: f32) -> Vec<crate::ui::hotbar::HotbarVertex> {
    let mut p = Painter::new(crate::ui::preview::font());
    let view = View { zoom, ..orbit.view };
    crate::ui::orbit::paint_globe(&mut p, orbit, view, 3.0, area, crate::ui::orbit::Light::PICKING, None, 1.0);
    p.vertices
}

/// **No style draws outside its area** -- the panel's close look is the
/// globe at its closest in a square a third of the screen wide, and a mesh
/// left unclipped painted the panel over -- and every style lays its
/// triangles down in whole quads, which is what the snapshot harness reads.
#[test]
fn no_style_draws_outside_its_area_and_every_one_lays_whole_quads() {
    let map = a_small_planet();
    let mut orbit = hexes_of(&map);
    orbit.view = View { longitude: 10.0, latitude: 20.0, zoom: 1.0 };
    orbit.picked = Some((20.0, 10.0));
    orbit.hover_place = Some((25.0, 0.0));
    let area = Rect::new(0.5, -0.4, 1.1, 0.2);
    for style in PlanetStyle::ALL {
        orbit.style = style;
        for zoom in [1.0, MOST_ZOOM] {
            let vertices = painted(&orbit, area, zoom);
            assert!(!vertices.is_empty(), "{style:?} drew nothing");
            assert_eq!(vertices.len() % 6, 0, "{style:?} at {zoom}: not whole quads");
            // The pixel globe and the ink lines may stand half a line's
            // width over; nothing more.
            let slack = 0.02;
            for v in &vertices {
                let [x, y] = v.position;
                assert!(
                    x >= area.x0 - slack && x <= area.x1 + slack && y >= area.y0 - slack && y <= area.y1 + slack,
                    "{style:?} at {zoom}: a corner at {x},{y} is outside {area:?}"
                );
            }
        }
    }
}
