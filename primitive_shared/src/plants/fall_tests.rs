use super::*;
use crate::types::{oriented, Axis, BLOCK_LEAVES, BLOCK_LOG};

/// A trunk of five over a cut at y 10, going east and dropping a cell onto
/// the ground; the crown falling with it.
fn down_a_slope() -> TreeFall {
    let log = oriented(BLOCK_LOG, Axis::X);
    let mut fall = TreeFall { stump: (0, 10, 0), toward: (1, 0), drop: -1, laid: Vec::new(), falling: Vec::new() };
    fall.laid = (11..=15).map(|y| (fall.landed_of((0, y, 0)), log)).collect();
    fall.falling = vec![((0, 16, 0), BLOCK_LEAVES), ((1, 15, 0), BLOCK_LEAVES)];
    fall
}

#[test]
fn a_quarter_turn_takes_every_cell_to_a_cell_and_back_whichever_way_it_falls() {
    for toward in [(1i8, 0i8), (-1, 0), (0, 1), (0, -1)] {
        for drop in [-3i8, -1, 0, 1] {
            let fall = TreeFall { stump: (5, 10, -7), toward, drop, laid: Vec::new(), falling: Vec::new() };
            for from in [(5, 11, -7), (5, 15, -7), (6, 13, -8), (4, 12, -6), (5, 10, -7)] {
                let to = fall.landed_of(from);
                assert_eq!(fall.stood_at(to), from, "{toward:?} {drop}: {from:?} -> {to:?} does not come back");
                // ...and it is where the turn itself puts the middle of the cell.
                let turned = fall.pose_of(middle(from), FALL_SECONDS);
                assert!(close(turned, middle(to)), "{toward:?} {drop}: {from:?} turns to {turned:?}, not {to:?}");
            }
            // The first log over the cut lies beside the stump, on the drop.
            let (dx, dz) = (i32::from(toward.0), i32::from(toward.1));
            assert_eq!(fall.landed_of((5, 11, -7)), (5 + dx, 11 + i32::from(drop), -7 + dz));
        }
    }
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-9)
}

#[test]
fn the_last_frame_of_a_fall_is_every_log_exactly_where_it_is_laid() {
    let fall = down_a_slope();
    for seconds in [FALL_SECONDS, FALL_SECONDS + 0.01, FALL_SECONDS + 10.0] {
        for &(cell, _) in &fall.laid {
            let pose = fall.laid_pose(cell, seconds);
            assert_eq!(pose.rotation, IDENTITY, "the log at {cell:?} is still turned at {seconds}s");
            assert_eq!(pose.scale, 1.0);
            // Bit for bit the cell's own corners: the mesher's numbers.
            for corner in [[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5], [0.5, -0.5, -0.5]] {
                let at = pose.place(corner);
                let want = [
                    f64::from(cell.0) + 0.5 + corner[0],
                    f64::from(cell.1) + 0.5 + corner[1],
                    f64::from(cell.2) + 0.5 + corner[2],
                ];
                assert_eq!(at, want, "the log at {cell:?} ends off its cell");
            }
        }
    }
}

#[test]
fn the_first_frame_of_a_fall_is_the_trunk_standing_over_its_stump() {
    let fall = down_a_slope();
    for (k, &(cell, _)) in fall.laid.iter().enumerate() {
        let pose = fall.laid_pose(cell, 0.0);
        let stood = (0, 11 + k as i32, 0);
        assert_eq!(fall.stood_at(cell), stood);
        assert!(close(pose.centre, middle(stood)), "log {k} starts at {:?}, not over the stump", pose.centre);
        // The laid log's axis is along the lane (+x); turned back, it stands up.
        assert!(close(apply(&pose.rotation, [1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]), "log {k} does not start upright");
    }
}

#[test]
fn a_tree_tips_slowly_then_faster_and_bounces_once_before_it_lies_still() {
    let steps: Vec<f64> = (0..=12).map(|i| tipped(TIP_SECONDS * i as f32 / 12.0)).collect();
    let gains: Vec<f64> = steps.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gains.windows(2).all(|g| g[1] > g[0]), "the tip does not speed up: {gains:?}");
    let quarter = std::f64::consts::FRAC_PI_2;
    assert!((tipped(TIP_SECONDS) - quarter).abs() < 1e-9, "it does not reach the ground at the end of the tip");
    let bounce = tipped(TIP_SECONDS + BOUNCE_SECONDS * 0.5);
    assert!(bounce < quarter - 0.03, "no bounce: {bounce}");
    assert_eq!(tipped(FALL_SECONDS), quarter);
    assert_eq!(tipped(FALL_SECONDS + 5.0), quarter);
}

#[test]
fn the_crown_is_gone_by_the_time_the_trunk_is_down_and_is_whole_while_it_falls() {
    let fall = down_a_slope();
    let (leaf, _) = fall.falling[0];
    assert_eq!(fall.falling_pose(leaf, 0.0).scale, 1.0);
    assert!(close(fall.falling_pose(leaf, 0.0).centre, middle(leaf)));
    assert_eq!(fall.falling_pose(leaf, FALL_SECONDS).scale, 0.0);
}

/// **The crown is whole for the whole of the tip** -- the same turn as the
/// trunk, nothing shrunk -- and only from the moment it hits is it crushed,
/// toward the ground the trunk lands on. It used to shrink away, every leaf
/// about its own middle, from seven tenths of the tip: with the trunk still
/// halfway up, the crown came apart into a lattice of slivers in the air.
#[test]
fn a_falling_crown_is_whole_in_the_air_and_is_crushed_onto_the_ground_only_once_it_lands() {
    let fall = down_a_slope();
    let ground = f64::from(fall.stump.1 + 1 + i32::from(fall.drop));
    for &(leaf, _) in &fall.falling {
        for i in 0..=24 {
            let seconds = TIP_SECONDS * i as f32 / 24.0;
            let pose = fall.falling_pose(leaf, seconds);
            assert_eq!(pose.scale, 1.0, "the leaf at {leaf:?} shrinks in the air at {seconds}s");
            assert_eq!(pose, fall.stood_pose(leaf, seconds), "the leaf at {leaf:?} leaves the tree's turn at {seconds}s");
        }
        // Over the bounce: no corner further off the ground than the whole
        // leaf's, and all of it on the ground by the end.
        let mut last = f64::INFINITY;
        for i in 1..12 {
            let seconds = TIP_SECONDS + BOUNCE_SECONDS * i as f32 / 12.0;
            let (crushed, whole) = (fall.falling_pose(leaf, seconds), fall.stood_pose(leaf, seconds));
            let top = |p: &Pose| {
                [[-0.5, 0.5, -0.5], [0.5, 0.5, 0.5], [-0.5, -0.5, 0.5], [0.5, -0.5, -0.5]]
                    .into_iter()
                    .map(|q| p.place(q)[1] - ground)
                    .fold(f64::MIN, f64::max)
            };
            assert!(
                top(&crushed).abs() <= top(&whole).abs() + 1e-9,
                "a crushed leaf stands further off the ground than a whole one at {seconds}s"
            );
            last = top(&crushed).abs();
        }
        assert!(last < 0.2, "the leaf at {leaf:?} is not down on the ground by the end: {last}");
    }
}

#[test]
fn a_tree_lands_over_the_bounce_from_nothing_to_all() {
    assert_eq!(landing(0.0), 0.0);
    assert_eq!(landing(TIP_SECONDS), 0.0);
    assert!(landing(TIP_SECONDS + BOUNCE_SECONDS * 0.5) > 0.3);
    assert_eq!(landing(FALL_SECONDS), 1.0);
    assert_eq!(landing(FALL_SECONDS + 3.0), 1.0);
}

#[test]
fn a_fall_lands_no_sooner_on_the_server_than_in_the_picture() {
    for rate in [1.0f32, 10.0, 20.0, 30.0, 60.0] {
        let ticks = landing_ticks(rate);
        assert!(ticks as f32 / rate >= FALL_SECONDS - 1e-6, "{ticks} ticks at {rate} Hz land early");
    }
}
