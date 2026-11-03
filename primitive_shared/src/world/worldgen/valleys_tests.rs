use super::*;

const SEA: f64 = SEA_LEVEL as f64;

#[test]
fn a_lowland_valley_floor_is_wider_than_an_upland_one_at_equal_flow() {
    for share in [0.0, 0.5, 1.0] {
        let lowland = Valley::of(30.0, share, SEA + 6.0, 1.0);
        let upland = Valley::of(30.0, share, SEA + 75.0, 1.0);
        assert!(
            lowland.floor_width() > 3.0 * upland.floor_width(),
            "at share {share}: lowland floor {} blocks, upland {}",
            lowland.floor_width(),
            upland.floor_width()
        );
        assert!(upland.wall > 4.0 * lowland.wall, "an upland's walls {} against a lowland's {}", upland.wall, lowland.wall);
    }
}

#[test]
fn a_valley_rises_away_from_its_line_and_never_falls() {
    for ground in [SEA + 4.0, SEA + 30.0, SEA + 90.0] {
        for wet in [0.0, 0.4, 1.0] {
            let valley = Valley::of(20.0, 0.6, ground, wet);
            let mut last = valley.height_at(0.0);
            assert!((last - valley.floor).abs() < 1e-9, "the line is on the floor");
            for d in 1..400 {
                let here = valley.height_at(f64::from(d));
                assert!(here >= last - 1e-9, "falls at {d} blocks: {last} to {here}");
                last = here;
            }
        }
    }
}

/// **The floor never rises downstream**: down a link the broad country only
/// falls, the share only grows, and the country lets the water be only more
/// (`fade`) -- and the floor, whatever the three are, follows them down.
#[test]
fn a_valley_floor_never_rises_downstream() {
    let mut worst: f64 = 0.0;
    for top in [SEA + 8.0, SEA + 40.0, SEA + 120.0] {
        let mut last = f64::INFINITY;
        for step in 0..=200 {
            let t = f64::from(step) / 200.0;
            let ground = top + (SEA + 1.0 - top) * t;
            let share = t.sqrt();
            let wet = smoothstep(SEA + 60.0, SEA + 20.0, ground);
            let floor = Valley::of(10.0 + 20.0 * share, share, ground, wet).floor;
            worst = worst.max(floor - last);
            last = floor;
        }
    }
    assert!(worst <= 1e-9, "a floor rose {worst} blocks downstream");
}

#[test]
fn a_curve_round_a_node_has_no_corner_and_meets_its_links_along_them() {
    // A right-angle turn of the 128-block lattice, cut at the middles.
    let piece = Piece::round((64.0, 0.0), (128.0, 0.0), (128.0, 64.0));
    let mut last_heading = None;
    let mut worst: f64 = 0.0;
    for step in 0..=64 {
        let s = f64::from(step) / 64.0;
        let (a, b) = (piece.at((s - 0.004).max(0.0)), piece.at((s + 0.004).min(1.0)));
        let heading = (b.1 - a.1).atan2(b.0 - a.0);
        if let Some(last) = last_heading {
            let turn: f64 = heading - last;
            worst = worst.max(turn.abs());
        }
        last_heading = Some(heading);
    }
    // Ninety degrees spread over the curve, never more than a few degrees
    // in a sixty-fourth of it.
    assert!(worst.to_degrees() < 5.0, "turned {:.1} degrees in one step", worst.to_degrees());
    let start = piece.nearest((64.0, 0.0));
    assert!(start.along.0 > 0.99, "leaves along the link in: {:?}", start.along);
    let end = piece.nearest((128.0, 64.0));
    assert!(end.along.1 > 0.99, "arrives along the link out: {:?}", end.along);
}

#[test]
fn the_soft_minimum_is_never_above_either_and_meets_the_lower_far_off() {
    for (a, b) in [(10.0, 30.0), (30.0, 10.0), (20.0, 21.0), (5.0, 5.0)] {
        let m = soft_min(a, b);
        assert!(m <= a.min(b) + 1e-12);
        assert!(m >= a.min(b) - RIM / 4.0 - 1e-12);
    }
    assert_eq!(soft_min(10.0, 30.0), 10.0);
}
