//! The chart's marks and the globe's names: what crosses which line.

use super::chart::{self, Marks};
use super::*;
use primitive_shared::worldgen::PlanetMap;

/// The planet the owner's picture of the chart was taken of: seed 1337,
/// medium. Read once for every test here.
fn the_owners_planet() -> &'static PlanetMap {
    static MAP: std::sync::OnceLock<PlanetMap> = std::sync::OnceLock::new();
    MAP.get_or_init(|| {
        WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Medium)
            .planet_overview(COLUMNS, ROWS)
            .expect("a planet")
    })
}

fn a_small_planet() -> PlanetMap {
    WorldGen::with_planet(1337, Preset::Normal, Zone::Temperate, primitive_shared::worldgen::Scale::Planet, PlanetSize::Small)
        .planet_overview(COLUMNS, ROWS)
        .expect("a planet")
}

fn chart_of(map: &PlanetMap, size: PlanetSize) -> Orbit {
    let mut orbit = Orbit::from_map(0, 1337, size, map).with_rivers(1337);
    orbit.style = PlanetStyle::Chart;
    orbit
}

/// The overview cell at fractional rows and columns, wrapped round the lap.
fn key_at(orbit: &Orbit, row: i32, column: i32) -> Option<(chart::Country, bool)> {
    let row = row.clamp(0, ROWS as i32 - 1) as usize;
    let column = column.rem_euclid(COLUMNS as i32) as usize;
    orbit.drawn_cell(row * COLUMNS + column).and_then(|c| chart::country_of(c).map(|k| (k, c.land)))
}

fn land_at(orbit: &Orbit, row: i32, column: i32) -> Option<bool> {
    let row = row.clamp(0, ROWS as i32 - 1) as usize;
    let column = column.rem_euclid(COLUMNS as i32) as usize;
    orbit.drawn_cell(row * COLUMNS + column).map(|c| c.land)
}

/// Points along every stroke of a mark, ends included.
fn along(marks: &Marks, mark: &chart::Mark) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    for &[a, b] in marks.strokes_of(mark) {
        for k in 0..=8 {
            let t = k as f32 / 8.0;
            out.push(draw::normalise([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]));
        }
    }
    out
}

/// The cells a great river runs beside, as the chart traced them.
fn wet(orbit: &Orbit) -> Vec<bool> {
    chart::rivers(&orbit.cells, &orbit.drawn, &orbit.river_field, orbit.river_top).1
}

/// **Every mark lies inside its own country, and no coast crosses it.**
/// The first chart put a mountain on every cell of mountain whatever stood
/// beside it, and the owner's picture had them on the shore. Here every
/// point along every stroke is over a cell of the mark's own country, and
/// the square of four cell centres round it -- the square a piece of coast
/// would be traced in -- has no sea at a corner.
#[test]
fn every_mark_lies_inside_its_own_country_and_off_every_coast() {
    for (map, size) in [(the_owners_planet().clone(), PlanetSize::Medium), (a_small_planet(), PlanetSize::Small)] {
        let orbit = chart_of(&map, size);
        let wet = wet(&orbit);
        for (name, marks) in [("coarse", &orbit.marks), ("fine", &orbit.marks_fine)] {
            assert!(marks.list.len() > 200, "{size:?} {name}: only {} marks on a whole planet", marks.list.len());
            for mark in &marks.list {
                let own = key_at(&orbit, grid_of_row(mark.centre), grid_of_column(mark.centre)).expect("a mark stands on a cell");
                assert_eq!(own.0, mark.country, "{size:?} {name}: a {:?} mark on {:?} ground", mark.country, own.0);
                for p in along(marks, mark) {
                    let (r, c) = chart::grid_of(p);
                    let cell = key_at(&orbit, r.floor() as i32, c.floor() as i32);
                    assert_eq!(cell, Some(own), "{size:?} {name}: a {:?} mark reaches {cell:?} ground at row {r}, column {c}", mark.country);
                    // The square of centres the point is in: its corners are
                    // the cells whose centres are either side of it.
                    let (r0, c0) = ((r - 0.5).floor() as i32, (c - 0.5).floor() as i32);
                    for (dr, dc) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        let i = (r0 + dr).clamp(0, ROWS as i32 - 1) as usize * COLUMNS + (c0 + dc).rem_euclid(COLUMNS as i32) as usize;
                        assert!(!wet[i], "{size:?} {name}: a river runs through a {:?} mark at row {r}, column {c}", mark.country);
                        assert_eq!(
                            land_at(&orbit, r0 + dr, c0 + dc),
                            Some(own.1),
                            "{size:?} {name}: a coast runs through a {:?} mark at row {r}, column {c}",
                            mark.country
                        );
                    }
                }
            }
        }
    }
}

fn grid_of_row(p: [f32; 3]) -> i32 {
    chart::grid_of(p).0.floor() as i32
}

fn grid_of_column(p: [f32; 3]) -> i32 {
    chart::grid_of(p).1.floor() as i32
}

/// **No two marks touch.** They stand on a lattice wider than a mark, and
/// the half-size marks that fill the small countries keep a cell clear of
/// every other: so the boxes of rows and columns their strokes reach never
/// meet, at either spacing.
#[test]
fn no_two_marks_of_the_chart_touch() {
    let orbit = chart_of(the_owners_planet(), PlanetSize::Medium);
    for (name, marks) in [("coarse", &orbit.marks), ("fine", &orbit.marks_fine)] {
        let boxes: Vec<(f32, f32, f32, f32)> = marks
            .list
            .iter()
            .map(|m| {
                let column = chart::grid_of(m.centre).1;
                chart::reach_of(marks.strokes_of(m), column)
            })
            .collect();
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                if a.1 < b.0 || b.1 < a.0 {
                    continue;
                }
                // Columns compared round the lap.
                let shift = ((b.2 - a.2) / COLUMNS as f32).round() * COLUMNS as f32;
                let (b2, b3) = (b.2 - shift, b.3 - shift);
                assert!(a.3 < b2 || b3 < a.2, "{name}: two marks touch: {a:?} and {b:?}");
            }
        }
    }
}

/// The landing screen at a 16:9 window, as `Menu::build_orbit` lays it
/// out: the globe left of the panel.
fn landing_area() -> Rect {
    Rect::new(-16.0 / 9.0, -1.0, 0.95, 1.0)
}

/// Where the names go for one view, with a fresh memory: the frame a
/// player sees the instant the globe stops at this view.
fn names_for(orbit: &Orbit, view: View, area: Rect) -> Vec<names::Placed> {
    *orbit.names.borrow_mut() = names::Memory::default();
    let disc = Disc::in_area(area, view.zoom);
    names::place(orbit, view, disc, area, crate::ui::lang::Language::English, 0.8, None, &chart::NAME_INK, 0.0)
}

/// The views the name tests turn the globe through: the whole way round
/// at four tilts and three distances.
fn views() -> Vec<View> {
    let mut out = Vec::new();
    for zoom in [1.0, 1.6, 3.0] {
        for latitude in [-35.0, 0.0, 25.0, 55.0] {
            for longitude in (0..360).step_by(20) {
                out.push(View { longitude: longitude as f32 - 180.0, latitude, zoom });
            }
        }
    }
    out
}

/// **No two placed names overlap.** The owner's picture had a land's name
/// written into a sea's ("HORNAVEI").
#[test]
fn no_two_placed_names_overlap() {
    let orbit = chart_of(the_owners_planet(), PlanetSize::Medium);
    let area = landing_area();
    let mut written = 0;
    for view in views() {
        let placed = names_for(&orbit, view, area);
        written += placed.len();
        for (i, a) in placed.iter().enumerate() {
            for b in &placed[i + 1..] {
                let apart = a.rect.x1 <= b.rect.x0 || b.rect.x1 <= a.rect.x0 || a.rect.y1 <= b.rect.y0 || b.rect.y1 <= a.rect.y0;
                assert!(apart, "{view:?}: \"{}\" is written over \"{}\"", a.text, b.text);
            }
        }
    }
    assert!(written > views().len() * 2, "hardly a name written in {} views: {written}", views().len());
}

/// **No name crosses the rim or a coast, and each is on its own side of
/// the coast.** The owner's picture had a desert's name running off the
/// globe ("Orvit Desert"), a continent's name on its coast and seas'
/// names over the shore. Measured against the ink the chart draws: the
/// coast's own pieces, turned for the view.
#[test]
fn no_placed_name_crosses_the_rim_or_a_coastline() {
    let orbit = chart_of(the_owners_planet(), PlanetSize::Medium);
    let area = landing_area();
    for view in views() {
        let disc = Disc::in_area(area, view.zoom);
        let coast: Vec<((f32, f32), (f32, f32))> = orbit
            .coast
            .iter()
            .chain(&orbit.rivers)
            .filter_map(|&[a, b]| {
                let (ea, eb) = (to_eye(view, a), to_eye(view, b));
                (ea[2] > 0.0 && eb[2] > 0.0).then(|| (draw::on_glass(disc, ea), draw::on_glass(disc, eb)))
            })
            .collect();
        for name in names_for(&orbit, view, area) {
            let reach = names::rim_reach(disc, name.rect);
            assert!(reach <= names::RIM_ADMIT + 1e-4, "{view:?}: \"{}\" reaches {reach} of the way to the rim", name.text);
            assert!(
                name.rect.x0 >= area.x0 && name.rect.x1 <= area.x1 && name.rect.y0 >= area.y0 && name.rect.y1 <= area.y1,
                "{view:?}: \"{}\" runs off the screen's globe",
                name.text
            );
            for &(a, b) in &coast {
                assert!(!chart::segment_meets(name.rect, a, b), "{view:?}: a coast or a river runs through \"{}\"", name.text);
            }
            let label = &orbit.labels[name.label];
            let middle = ((name.rect.x0 + name.rect.x1) / 2.0, (name.rect.y0 + name.rect.y1) / 2.0);
            let under = pick(disc, view, middle).and_then(|(lat, lon)| orbit.cell_at(lat, lon)).expect("a name over the globe");
            match label.kind {
                Kind::Sea => assert!(!under.land, "{view:?}: the sea's name \"{}\" is written on land", name.text),
                Kind::Continent | Kind::Range => assert!(under.land, "{view:?}: \"{}\" is written out at sea", name.text),
                _ => {}
            }
        }
    }
}

/// **A name does not flick on and off while the globe turns.** Turned a
/// quarter of a degree a frame, the whole way round, every name's life is
/// runs of frames written and frames not, and none of those runs in the
/// middle is shorter than a few frames: a name grazing the rim or a coast
/// is kept on easier terms than it was let in on.
#[test]
fn a_name_does_not_flicker_while_the_globe_turns() {
    let orbit = chart_of(the_owners_planet(), PlanetSize::Medium);
    let area = landing_area();
    *orbit.names.borrow_mut() = names::Memory::default();
    let frames = 720;
    let mut shown = vec![Vec::with_capacity(frames); orbit.labels.len()];
    for frame in 0..frames {
        let view = View { longitude: -180.0 + frame as f32 * 0.5, latitude: 25.0, zoom: 1.0 };
        let disc = Disc::in_area(area, view.zoom);
        let clock = frame as f32 / 60.0;
        let placed =
            names::place(&orbit, view, disc, area, crate::ui::lang::Language::English, 0.8, None, &chart::NAME_INK, clock);
        for (label, line) in shown.iter_mut().enumerate() {
            line.push(placed.iter().any(|p| p.label == label));
        }
    }
    for (label, line) in shown.iter().enumerate() {
        let mut runs = Vec::new();
        let mut start = 0;
        for i in 1..=line.len() {
            if i == line.len() || line[i] != line[start] {
                runs.push((line[start], start, i - start));
                start = i;
            }
        }
        // The first and last runs are cut by the ends of the test.
        for &(on, at, length) in runs.iter().skip(1).take(runs.len().saturating_sub(2)) {
            assert!(
                length >= 4,
                "\"{}\" was {} for only {length} frames at frame {at}",
                orbit.labels[label].name(primitive_shared::placenames::Tongue::English),
                if on { "written" } else { "left off" }
            );
        }
    }
}

/// **The chart is picked where it is drawn.** Its marks and names are
/// drawn over it and pick nothing; a tap on the globe puts the cross at
/// the place under the finger, and the cross is drawn back on that same
/// point -- the house rule that a thing that hit-tests is the exact
/// inverse of what draws it.
#[test]
fn a_tap_on_the_chart_puts_the_cross_where_the_finger_was() {
    let mut orbit = chart_of(the_owners_planet(), PlanetSize::Medium);
    orbit.area = landing_area();
    orbit.view = View { longitude: 20.0, latitude: 25.0, zoom: 1.0 };
    let disc = Disc::in_area(orbit.area, orbit.view.zoom);
    for (dx, dy) in [(0.0, 0.0), (0.31, -0.2), (-0.5, 0.42), (0.6, 0.6)] {
        let at = (disc.cx + dx * disc.r, disc.cy + dy * disc.r);
        orbit.tap(at);
        let (lat, lon) = orbit.picked.expect("a tap on the globe picks");
        let (drawn, _) = project(disc, orbit.view, lat, lon).expect("the cross is on the near side");
        assert!((drawn.0 - at.0).abs() < 1e-4 && (drawn.1 - at.1).abs() < 1e-4, "tapped {at:?}, the cross is drawn at {drawn:?}");
    }
}

/// **The great rivers are drawn where the world has them**: on land low
/// enough for a river to be cut, out to the sea -- some of them end at a
/// coast's ink -- and on a planet whose rivers stand closer together than
/// the orbit's grid can draw, not at all rather than as noise.
#[test]
fn the_great_rivers_run_on_low_land_out_to_the_sea() {
    let orbit = chart_of(the_owners_planet(), PlanetSize::Medium);
    assert!(orbit.rivers.len() > 50, "only {} pieces of river on the medium planet", orbit.rivers.len());
    let low = primitive_shared::worldgen::SEA_LEVEL + orbit.river_top;
    let mut mouths = 0;
    for &[a, b] in &orbit.rivers {
        // A piece's middle: its ends lie on the edges of its square, which
        // are as much the next square's.
        {
            let p = draw::normalise([a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
            let (r, c) = chart::grid_of(p);
            let (r0, c0) = ((r - 0.5).floor() as i32, (c - 0.5).floor() as i32);
            let corners: Vec<&primitive_shared::worldgen::PlanetCell> = [(0, 0), (0, 1), (1, 0), (1, 1)]
                .iter()
                .map(|&(dr, dc)| {
                    let row = (r0 + dr).clamp(0, ROWS as i32 - 1) as usize;
                    orbit.drawn_cell(row * COLUMNS + (c0 + dc).rem_euclid(COLUMNS as i32) as usize).expect("read")
                })
                .collect();
            assert!(corners.iter().filter(|c| c.land).count() >= 2, "a river out at sea at row {r}, column {c}");
            assert!(corners.iter().all(|c| !c.land || c.height < low), "a river up a hill at row {r}, column {c}");
            if corners.iter().any(|c| !c.land) {
                mouths += 1;
            }
        }
    }
    assert!(mouths > 3, "only {mouths} river ends reach the sea");
    let gen = |size| WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, size);
    assert!(gen(PlanetSize::Large).planet_great_river_rows(COLUMNS, ROWS, &[64]).is_none(), "the large planet's rivers drawn as noise");
}
