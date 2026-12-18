use super::*;

fn distance(a: PestlePose, b: PestlePose) -> f32 {
    (0..3).map(|k| (a.offset[k] - b.offset[k]).abs()).sum::<f32>() + (a.lean - b.lean).abs()
}

#[test]
fn a_stroke_starts_and_ends_at_rest() {
    assert!(distance(pestle_pose(Some(0.0)), PestlePose::REST) < 1e-5);
    assert!(distance(pestle_pose(Some(1.0)), PestlePose::REST) < 1e-5);
}

#[test]
fn the_pestle_never_snaps_from_one_frame_to_the_next() {
    // A frame at sixty a second is a forty-third of a stroke: no step of it
    // may move the pestle more than a sliver of the whole way round.
    let frames = (STROKE_DRAWN_SECONDS * 60.0).ceil() as usize;
    let mut last = PestlePose::REST;
    let mut largest = 0.0f32;
    for f in 0..=frames + 2 {
        let pose = if f > frames { pestle_pose(None) } else { pestle_pose(Some(f as f32 / frames as f32)) };
        largest = largest.max(distance(pose, last));
        last = pose;
    }
    assert!(largest < 0.08, "a frame moved the pestle {largest}");
}

#[test]
fn the_stroke_eases_in_and_out_rather_than_turning_a_corner() {
    // Still at both ends: the first and the last hundredth move it far less
    // than a hundredth of the middle does.
    let step = |a: f32, b: f32| distance(pestle_pose(Some(a)), pestle_pose(Some(b)));
    assert!(step(0.0, 0.01) < step(0.5, 0.51) * 0.2);
    assert!(step(0.99, 1.0) < step(0.5, 0.51) * 0.3);
}

#[test]
fn the_pestle_goes_round_and_down_in_one_stroke() {
    let poses: Vec<PestlePose> = (0..=100).map(|i| pestle_pose(Some(i as f32 / 100.0))).collect();
    let west = poses.iter().map(|p| p.offset[0]).fold(f32::MAX, f32::min);
    let north = poses.iter().map(|p| p.offset[2]).fold(f32::MAX, f32::min);
    let south = poses.iter().map(|p| p.offset[2]).fold(f32::MIN, f32::max);
    let low = poses.iter().map(|p| p.offset[1]).fold(f32::MAX, f32::min);
    assert!(west < -1.0 / 16.0 && north < -0.5 / 16.0 && south > 0.5 / 16.0, "it did not go round");
    assert!(low < 0.0, "it never pressed down");
}

#[test]
fn a_stroke_heard_mid_stroke_waits_for_the_one_being_drawn() {
    let mut m = Mortars::default();
    m.found_in(ChunkPos::new(0, 0), [(1, 2, 3)]);
    m.heard((1, 2, 3), 1, 8);
    m.advance(0.3);
    m.heard((1, 2, 3), 2, 8);
    let p = m.pounding[&(1, 2, 3)];
    assert!(p.queued && p.stroke.is_some_and(|t| t > 0.29), "the second stroke restarted the first");
    let pressed: usize = (0..60).map(|_| m.advance(1.0 / 60.0).len()).sum();
    assert_eq!(pressed, 2, "two strokes are two presses");
}

#[test]
fn the_contents_go_to_paste_with_the_strokes_counted() {
    let mut m = Mortars::default();
    m.found_in(ChunkPos::new(0, 0), [(1, 2, 3)]);
    m.heard((1, 2, 3), 4, 8);
    let ground = m.drawn().next().map(|(_, g, _)| g);
    assert_eq!(ground, Some(0.5));
}

#[test]
fn a_pestle_at_rest_leans_on_the_rim_and_stands_up_to_work() {
    // Left as a pestle is left, a third of a right angle off upright; up off
    // the rim at the top of a stroke.
    let rest = PestlePose::REST.lean.abs();
    assert!((0.5..0.62).contains(&rest), "at rest it leans {rest} rad");
    let working = pestle_pose(Some(0.5)).lean.abs();
    assert!(working < rest * 0.5, "it does not stand up to work: {working} rad");
}
