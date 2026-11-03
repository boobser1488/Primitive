use super::*;

/// Seed 1337's stars as they stood before they were drawn as discs:
/// how many, their directions summed, and their light summed.
const PINNED: (usize, [f32; 3], f32) = (6545, [256.7657, 1238.9525, -37.000633], 3951.1343);

#[test]
fn the_same_seed_is_the_same_sky_and_two_seeds_are_two_skies() {
    let (a, again, b) = (StarField::generate(1337), StarField::generate(1337), StarField::generate(1338));
    assert_eq!(a.stars, again.stars, "one seed made two different lists of stars");
    assert!(a.texels == again.texels, "one seed painted two different pictures");
    assert!(a.texels != b.texels, "seeds 1337 and 1338 share a sky");
    // Not merely different somewhere: the bright stars, the ones a
    // player would recognise, are not in the same places.
    let bright = |field: &StarField| -> Vec<(u32, u32, u32)> {
        field.stars.iter().filter(|s| s.light.iter().cloned().fold(0.0, f32::max) > 0.9).map(|s| cell_of(s.dir)).collect()
    };
    let (bright_a, bright_b) = (bright(&a), bright(&b));
    let shared = bright_a.iter().filter(|c| bright_b.contains(c)).count();
    assert!(shared * 4 < bright_a.len(), "{shared} of {} bright stars are where the other seed has one", bright_a.len());
    assert!((a.band_normal.dot(b.band_normal)).abs() < 0.999, "both seeds' bands run the same way");
}

#[test]
fn every_world_has_its_pole_star_on_the_pole_and_its_pointers_lined_up_on_it() {
    for seed in [0, 1, 1337, 99_999] {
        let field = StarField::generate(seed);
        assert_eq!(field.stars[0].dir, POLE, "seed {seed}: the first star is not the pole star");
        let (face, column, row) = cell_of(POLE);
        assert_eq!((column, row), (STAR_GRID, STAR_GRID), "the pole is not in the middle of its cell");
        let i = ((face * FACE_CELLS + row) * FACE_CELLS + column) as usize * 4;
        assert!(field.texels[i..i + 3].iter().any(|&b| b > 150), "seed {seed}: no star painted on the pole");
        // The bowl's far side, extended, runs to the pole.
        let pointer = &field.figures[0];
        let (near, far) = (field.stars[pointer[0]].dir, field.stars[pointer[1]].dir);
        let plane = near.cross(far).normalize();
        assert!(plane.dot(POLE).abs() < 0.01, "seed {seed}: the pointers do not point at the pole");
    }
}

#[test]
fn a_figure_s_stars_are_bright_and_each_has_a_cell_of_its_own() {
    let field = StarField::generate(7);
    assert_eq!(field.figures.len(), FIGURES + 1);
    for figure in &field.figures {
        let cells: Vec<_> = figure.iter().map(|&i| cell_of(field.stars[i].dir)).collect();
        for (i, a) in cells.iter().enumerate() {
            assert!(!cells[i + 1..].contains(a), "two stars of one figure share a cell");
        }
        for &i in figure {
            let lead = field.stars[i].light.iter().cloned().fold(0.0, f32::max);
            assert!(lead > LEVELS[3], "a figure has a star of {lead}, as faint as the field");
            assert!(field.stars[i].big, "a figure's star is drawn the size of a field star");
        }
    }
}

#[test]
fn the_band_is_a_band_and_not_a_veil() {
    // Bright along its own great circle, dark a quarter turn off it.
    let field = StarField::generate(42);
    let (face, column, row) = cell_of(field.band_normal);
    let i = (((face + FACES) * FACE_CELLS + row) * FACE_CELLS + column) as usize * 4 + 3;
    assert_eq!(field.texels[i], 0, "the band's pole is inside the band");
    let band = &field.texels[field.texels.len() / 4..field.texels.len() / 2];
    let lit = band.chunks(4).filter(|t| t[3] > 0).count();
    let share = lit as f32 / (band.len() / 4) as f32;
    assert!((0.08..0.45).contains(&share), "the band covers {share:.2} of the sky");
}

#[test]
fn a_cell_s_middle_falls_in_that_cell() {
    for face in 0..FACES {
        // Not the outermost row and column: those are half cells whose
        // middles lie on the face's edge, where the neighbouring face
        // wins the tie -- in the shader as here.
        for (column, row) in [(1, 1), (1, 299), (STAR_GRID, STAR_GRID), (17, 233), (299, 1)] {
            assert_eq!(cell_of(cell_centre(face, column, row)), (face, column, row));
        }
    }
}

#[test]
fn the_pole_star_stands_as_high_as_the_latitude_due_north_all_night() {
    for latitude in [-60.0f32, -20.0, 0.0, 15.0, 45.0, 72.0, 89.0] {
        for hour in [0.0f32, 0.13, 0.5, 0.77] {
            // Shares of a year: the game's days 0, 9.5 and 31 of forty.
            for year in [0.0f32, 0.2375, 0.775] {
                let frame = sky_frame(hour, year, latitude);
                let pole = to_world(frame, POLE);
                let elevation = pole.y.clamp(-1.0, 1.0).asin().to_degrees();
                assert!((elevation - latitude).abs() < 0.05, "at {latitude} the pole stands at {elevation}");
                if latitude.abs() < 89.0 {
                    assert!(pole.x.abs() < 1e-4 && pole.z < 0.0, "at {latitude} the pole is not due north: {pole}");
                }
            }
        }
    }
}

#[test]
fn shooting_stars_are_rare_brief_and_fall_one_way() {
    // Two game days of two day lengths, looked at sixty times a second.
    for day in [1200.0f64, 1800.0] {
        let hours = 48.0;
        let step = 1.0 / 60.0;
        // Which one, first seen, last seen, how far along when last seen.
        let mut seen: Vec<(u32, f64, f64, f32)> = Vec::new();
        let mut t = 0.0;
        while t < hours / 24.0 * day {
            if let Some(m) = meteor_at(t / day, day) {
                match seen.last_mut() {
                    Some(last) if last.0 == m.id && t - last.2 < 0.1 => {
                        assert!(m.progress > last.3, "a shooting star went backwards along its arc");
                        last.2 = t;
                        last.3 = m.progress;
                    }
                    _ => seen.push((m.id, t, t, m.progress)),
                }
            }
            t += step;
        }
        let per_hour = seen.len() as f64 / hours;
        assert!(
            (METEORS_PER_HOUR * 0.6..METEORS_PER_HOUR * 1.4).contains(&per_hour),
            "a {day}-second day has {per_hour:.2} shooting stars a game hour, not about {METEORS_PER_HOUR}"
        );
        for (id, first, last, _) in &seen {
            let lasted = last - first;
            assert!(
                (METEOR_SECONDS.0 - 2.0 * step..=METEOR_SECONDS.1).contains(&lasted),
                "shooting star {id} lasted {lasted:.2} s"
            );
        }
    }
}

#[test]
fn bright_stars_come_in_colours_and_faint_ones_are_white() {
    let field = StarField::generate(1337);
    let lead = |s: &Star| s.light.iter().cloned().fold(0.0, f32::max);
    let (mut blue, mut red, mut bright) = (0, 0, 0);
    for star in &field.stars {
        let [r, _, b] = star.light;
        let least = star.light.iter().cloned().fold(f32::MAX, f32::min);
        if lead(star) <= LEVELS[0] + 1e-4 {
            assert!(least / lead(star) > 0.85, "a faint star is coloured: {:?}", star.light);
        }
        if lead(star) >= LEVELS[3] - 1e-4 {
            bright += 1;
            blue += usize::from(b > r * 1.3);
            red += usize::from(r > b * 2.0);
        }
    }
    assert!(blue * 20 > bright, "{blue} of {bright} bright stars are blue");
    assert!(red * 10 > bright, "{red} of {bright} bright stars are orange or red");
    assert!((blue + red) * 2 < bright * 3, "nearly every bright star is strongly coloured");
}

#[test]
fn every_star_is_found_again_from_its_cell_to_a_hundredth_of_a_cell() {
    let field = StarField::generate(1337);
    let side = FACE_CELLS as usize;
    let grid = STAR_GRID as f32;
    let mut found = 0;
    let mut sharing = std::collections::HashMap::new();
    for star in &field.stars {
        *sharing.entry(cell_of(star.dir)).or_insert(0) += 1;
    }
    for star in &field.stars {
        let (face, column, row) = cell_of(star.dir);
        // Two stars in one cell: only one of them is in the picture, as
        // only one ever was, and two faint ones look alike byte for byte.
        if sharing[&(face, column, row)] > 1 {
            continue;
        }
        let i = ((face as usize * side + row as usize) * side + column as usize) * 4;
        let bytes = star.light.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
        assert_eq!(field.texels[i..i + 3], bytes, "a star alone in its cell is not in it");
        let j = (((face + FACES) as usize * side + row as usize) * side + column as usize) * 4;
        let u = column as f32 - grid + offset_of(field.texels[j]);
        let v = row as f32 - grid + offset_of(field.texels[j + 1]);
        // The chord, not `acos` of the dot: an f32 dot this close to one
        // leaves a third of a milliradian of noise in the angle.
        let apart = (face_point(face, u, v) - star.dir).length();
        assert!(apart < 0.01 / grid, "a star is drawn {:.3} cells from where it is", apart * grid);
        found += 1;
    }
    assert!(found * 10 > field.stars.len() * 9, "only {found} of {} stars hold their own cell", field.stars.len());
}

#[test]
fn a_star_by_a_face_s_edge_is_painted_on_the_face_over_the_edge_too() {
    // Every star within a cell of an edge of its face: the face across that
    // edge holds it too, in a cell of its own edge row, pointing at the
    // same place -- or a disc there is cut along the cube's edge.
    let field = StarField::generate(1337);
    let side = FACE_CELLS as usize;
    let grid = STAR_GRID as f32;
    let mut checked = 0;
    for star in field.stars.iter().filter(|s| !s.big) {
        let (home, u, v) = face_of(star.dir);
        if (1.0 - u.abs().max(v.abs())) * grid > 0.4 {
            continue;
        }
        for face in (0..FACES).filter(|&f| f != home) {
            let Some((fu, fv)) = on_face(face, star.dir) else { continue };
            if fu.abs().max(fv.abs()) > 1.0 + 0.4 / grid || fu.abs().min(fv.abs()) > 1.0 {
                continue;
            }
            let (column, row) = ((fu * grid).round().clamp(-grid, grid) + grid, (fv * grid).round().clamp(-grid, grid) + grid);
            let lead = star.light.iter().cloned().fold(0.0, f32::max);
            let held = [0, 2].iter().any(|&slot| {
                let i = (((face + slot * FACES) as usize * side + row as usize) * side + column as usize) * 4;
                field.texels[i..i + 3].iter().any(|&b| f32::from(b) >= lead * 255.0 - 1.0)
            });
            assert!(held, "a star by an edge is missing over it");
            checked += 1;
        }
    }
    assert!(checked > 10, "only {checked} stars by an edge in a whole sky");
}

#[test]
fn the_stars_of_a_seed_stand_where_they_stood_before_they_were_drawn_round() {
    // The disc changed how a star is drawn and nothing about where it is:
    // the list of seed 1337, summed, is the list it was.
    let field = StarField::generate(1337);
    let sum = field.stars.iter().fold(Vec3::ZERO, |a, s| a + s.dir);
    let light: f32 = field.stars.iter().map(|s| s.light.iter().sum::<f32>()).sum();
    println!("{} stars, directions summed {sum:?}, light {light}", field.stars.len());
    assert_eq!(field.stars.len(), PINNED.0);
    assert!((sum - Vec3::from(PINNED.1)).length() < 1e-2, "the stars of seed 1337 moved: {sum:?}");
    assert!((light - PINNED.2).abs() < 1e-1, "the stars of seed 1337 changed colour: {light}");
}
