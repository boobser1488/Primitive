use super::*;

/// Ground solid below `ground`, with a sealed pocket of air at y 20..28
/// in the middle of the column and, if `shaft`, a one-block shaft from
/// the pocket up to the open air.
fn column(ground: usize, shaft: bool) -> [Joins; SECTIONS] {
    connectivity(
        |x, y, z| {
            let pocket = (4..12).contains(&x) && (4..12).contains(&z) && (20..28).contains(&y);
            let shaft = shaft && x == 8 && z == 8 && (20..ground).contains(&y);
            y < ground && !pocket && !shaft
        },
        ground as i32 + 1,
    )
}

fn walk_over(eye_height: f32, around: impl Fn((i32, i32)) -> [Joins; SECTIONS]) -> Vec<((i32, i32), Shown)> {
    let radius = 2;
    let offsets: Vec<(i32, i32)> = (-radius..=radius)
        .flat_map(|dz| (-radius..=radius).map(move |dx| (dx, dz)))
        .collect();
    let joins: Vec<[Joins; SECTIONS]> = offsets.iter().map(|&o| around(o)).collect();
    let mut walk = Walk::default();
    // Every column drawn to the top, so the ceiling of the walk is the
    // world's and these tests are about joins alone.
    let columns = offsets.iter().zip(joins.iter()).map(|(&o, j)| (o, j, 383.0));
    let shown = walk.run(eye_height, radius, columns);
    offsets.iter().map(|&o| (o, shown(o))).collect()
}

#[test]
fn every_pair_of_faces_has_a_bit_of_its_own() {
    let mut all = 0;
    for a in 0..6 {
        for b in a + 1..6 {
            let bit = pair_bit(a, b);
            assert_eq!(bit, pair_bit(b, a));
            assert_eq!(all & bit, 0, "faces {a} and {b} share a bit with another pair");
            all |= bit;
        }
    }
    assert_eq!(all, ALL_JOINED);
}

#[test]
fn a_section_of_rock_joins_nothing_and_a_section_of_air_joins_everything() {
    let joins = connectivity(|_, y, _| y < 32, 32);
    assert_eq!(joins[0], 0);
    assert_eq!(joins[1], 0);
    assert_eq!(joins[2], ALL_JOINED);
    assert_eq!(joins[SECTIONS - 1], ALL_JOINED);
}

#[test]
fn a_floor_across_a_section_keeps_its_top_from_its_bottom() {
    let joins = connectivity(|_, y, _| y == 8, 9)[0];
    assert_eq!(joins & pair_bit(0, 1), 0, "sight went through a whole floor");
    assert_ne!(joins & pair_bit(0, 2), 0, "the air over the floor reaches the east face");
    assert_ne!(joins & pair_bit(1, 2), 0, "the air under the floor reaches the east face");
}

#[test]
fn a_cave_sealed_under_the_ground_is_not_drawn_from_the_surface() {
    // Ground to y = 48: sections 0..=2 rock, the pocket in section 1.
    for (offset, shown) in walk_over(60.0, |_| column(48, false)) {
        assert_eq!(
            shown,
            Shown::Sections(2, SECTIONS as u8 - 1),
            "column {offset:?}: only the rock the turf lies on can be seen"
        );
    }
}

#[test]
fn a_cave_with_a_shaft_to_the_sky_is_drawn_from_the_surface() {
    let shown = walk_over(60.0, |o| column(48, o == (1, 0)));
    let (_, at_shaft) = shown.iter().find(|(o, _)| *o == (1, 0)).unwrap();
    assert!(
        matches!(at_shaft, Shown::Sections(lo, _) if *lo <= 1),
        "the pocket under the shaft is in sight down the shaft: {at_shaft:?}"
    );
}

#[test]
fn an_eye_in_a_sealed_cave_does_not_draw_the_surface() {
    let shown = walk_over(24.0, |_| column(48, false));
    for (offset, shown) in shown {
        match offset {
            (0, 0) => assert_eq!(shown, Shown::Sections(0, 2), "the eye's own column, round the pocket"),
            (-1..=1, 0) | (0, -1..=1) => assert_eq!(shown, Shown::Sections(1, 1), "beside the pocket"),
            _ => assert_eq!(shown, Shown::Hidden, "column {offset:?} is behind rock"),
        }
    }
}

#[test]
fn an_eye_over_the_top_of_the_world_draws_every_column_whole() {
    for (_, shown) in walk_over(500.0, |_| column(48, false)) {
        assert_eq!(shown, Shown::Whole);
    }
}

#[test]
fn a_window_holds_every_triangle_that_touches_its_sections() {
    // Triangles of every height and span the mesher makes: floors and
    // ceilings on section planes, walls up to three sections tall.
    let mut heights = Vec::new();
    let mut seed = 7u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 8) as usize
    };
    for _ in 0..600 {
        let low = (next() % 380) as f32;
        let high = (low + (next() % 50) as f32).min(384.0);
        heights.push([low, high, low]);
    }
    let first = 40;
    let mut group: Vec<u32> = (0..heights.len() as u32 * 3).collect();
    let height_of = |index: u32| heights[index as usize / 3][index as usize % 3];
    let mut index = SectionIndex::default();
    let mut scratch = Vec::new();
    sort_group(&mut group, &mut scratch, height_of, first, &mut index.starts[0], &mut index.reach[0]);

    let mut sorted = group.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..heights.len() as u32 * 3).collect::<Vec<_>>(), "a triangle was lost or doubled");
    assert_eq!(index.starts[0][SECTIONS], first + group.len() as u32);

    for lo in 0..SECTIONS as u8 {
        for hi in lo..SECTIONS as u8 {
            let (from, to) = index.window(lo, hi)[0];
            for (at, tri) in group.chunks_exact(3).enumerate() {
                let tri_heights = tri.iter().map(|&i| height_of(i));
                let (low, high) = tri_heights.fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(y), h.max(y)));
                let (foot, head) = band(low, high);
                if foot <= hi as usize && head >= lo as usize {
                    let position = first + at as u32 * 3;
                    assert!(
                        (from..to).contains(&position),
                        "sections {lo}..={hi}: the triangle over {low}..{high} is outside {from}..{to}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_floor_on_a_section_plane_is_filed_with_the_air_above_it() {
    assert_eq!(band(16.0, 16.0), (0, 1));
    assert_eq!(band(0.0, 0.0), (0, 0));
    assert_eq!(band(383.0, 384.0), (23, 23));
}

#[test]
fn the_walk_goes_no_higher_than_a_section_over_the_highest_thing_drawn() {
    // Ground to 48, nothing drawn above 50: the walk stops at section 4.
    let joins = column(48, false);
    let offsets: Vec<(i32, i32)> = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (dx, dz))).collect();
    let mut walk = Walk::default();
    {
        let shown = walk.run(60.0, 1, offsets.iter().map(|&o| (o, &joins, 50.0)));
        for &offset in &offsets {
            assert_eq!(shown(offset), Shown::Sections(2, 4), "column {offset:?}");
        }
    }
    // An eye above all of it still walks from where it is.
    let shown = walk.run(200.0, 1, offsets.iter().map(|&o| (o, &joins, 50.0)));
    assert!(matches!(shown((0, 0)), Shown::Sections(_, 12)), "{:?}", shown((0, 0)));
}
