use super::*;
use std::time::Duration;

#[test]
fn strokes_at_the_arms_rhythm_all_count() {
    let mut m = Mortars::new();
    let t = Instant::now();
    for n in 1..=5u32 {
        let at = t + Duration::from_secs_f32(0.8 * n as f32);
        assert_eq!(m.stroke((1, 2, 3), at), Some(n));
    }
}

#[test]
fn a_stroke_every_frame_counts_one_in_every_arms_swing() {
    // A client sending a stroke a frame grinds no faster than the floor.
    let mut m = Mortars::new();
    let t = Instant::now();
    let counted = (0..120).filter_map(|f| m.stroke((0, 0, 0), t + Duration::from_millis(f * 16))).count();
    let seconds = 120.0 * 0.016;
    assert!(counted as f32 <= seconds / STROKE_FLOOR_SECONDS + 1.0, "{counted} strokes in {seconds} s");
}

#[test]
fn two_bowls_keep_two_counts_and_a_forgotten_one_starts_again() {
    let mut m = Mortars::new();
    let t = Instant::now();
    m.stroke((0, 0, 0), t);
    m.stroke((5, 0, 0), t);
    m.stroke((5, 0, 0), t + Duration::from_secs(1));
    assert_eq!((m.done((0, 0, 0)), m.done((5, 0, 0))), (1, 2));
    m.forget((5, 0, 0));
    assert_eq!(m.done((5, 0, 0)), 0);
}
