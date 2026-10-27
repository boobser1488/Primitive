use super::*;
use crate::types::{block_drop, is_collidable, is_known_block, is_opaque, placed, spends, BLOCK_AIR, BLOCK_PINE_LOG, BLOCK_SAXAUL_LOG};

/// Every hollow log there can be: each wood, each way it lies.
fn every_hollow_log() -> Vec<BlockId> {
    WOODS
        .iter()
        .flat_map(|&log| [Axis::X, Axis::Z].map(|axis| hollow_log(log, axis).expect("a wood of the table")))
        .collect()
}

fn volume((a, b): ([f32; 3], [f32; 3])) -> f32 {
    (b[0] - a[0]) * (b[1] - a[1]) * (b[2] - a[2])
}

fn overlap(a: ([f32; 3], [f32; 3]), b: ([f32; 3], [f32; 3])) -> bool {
    (0..3).all(|k| a.0[k] < b.1[k] && b.0[k] < a.1[k])
}

#[test]
fn a_hollow_log_is_one_cell_and_comes_back_as_one() {
    for id in every_hollow_log() {
        assert!(is_known_block(id), "{id:#06x} is an id the anti-cheat calls invented");
        assert_eq!(block_drop(id), Some(carried(id)), "{id:#06x} broke into something else");
        assert_eq!(crate::types::block_drop_count(id), 1, "a hollow log broke into more than one");
        // Carried, it is laid again as the same wood, along either axis.
        for (clicked, axis) in [((1, 0, 0), Axis::X), ((0, 0, -1), Axis::Z)] {
            let again = placed(carried(id), 0.0, clicked);
            assert!(is_known_block(again));
            assert!(spends(carried(id), again), "the pack's hollow log does not pay for {again:#06x}");
            assert_eq!(super::axis(again), axis);
            assert_eq!(log_of(again), log_of(id), "laid again in another wood");
        }
    }
}

#[test]
fn a_hollow_log_has_four_walls_round_an_empty_core_open_at_both_ends() {
    for axis in [Axis::X, Axis::Z] {
        let walls = walls(axis);
        let core = core(axis);
        let along = if axis == Axis::X { 0 } else { 2 };
        // Open at both ends: the core runs the whole length of the cell.
        assert_eq!((core.0[along], core.1[along]), (0.0, 1.0), "the core of a log along {axis:?} is shut");
        for (i, &wall) in walls.iter().enumerate() {
            assert!(!overlap(wall, core), "wall {i} is in the core");
            for &other in &walls[i + 1..] {
                assert!(!overlap(wall, other), "two walls overlap");
            }
            assert!(wall.1[along] - wall.0[along] == 1.0, "a wall stops short of an end");
        }
        // Together the walls are the cell less the core: nothing else is open.
        let walled: f32 = walls.iter().map(|&w| volume(w)).sum();
        assert!((walled + volume(core) - 1.0).abs() < 1e-6, "the walls and the core are not the cell");
        // The core is the middle ten sixteenths, square.
        let across = if axis == Axis::X { 2 } else { 0 };
        assert_eq!(core.1[across] - core.0[across], 10.0 / 16.0);
        assert_eq!(core.1[1] - core.0[1], 10.0 / 16.0);
    }
}

#[test]
fn a_hollow_log_is_collided_as_its_walls_inside_its_cell() {
    for id in every_hollow_log() {
        let mut boxes = Vec::new();
        crate::geometry::for_each_block_box(id, 4, 20, -7, |_, _, _| BLOCK_AIR, |a, b| boxes.push((a, b)));
        assert_eq!(boxes.len(), 4, "{id:#06x} is not four walls to a body");
        for (a, b) in &boxes {
            assert!(a[0] >= 4.0 && b[0] <= 5.0 && a[1] >= 20.0 && b[1] <= 21.0 && a[2] >= -7.0 && b[2] <= -6.0,
                "a wall of {id:#06x} reaches out of its cell: {a:?}..{b:?}");
        }
        assert!(is_collidable(id), "a hollow log is walked through");
        // Light goes along the core, so it is not opaque, and the faces beside
        // it are drawn.
        assert!(!is_opaque(id), "a hollow log is opaque, and nothing is seen through it");
    }
}

#[test]
fn a_player_does_not_fit_in_the_core_and_a_hare_does() {
    assert!(!player_fits(), "a player fits in a hollow log");
    // **It is the height that keeps a player out, in every posture**: a
    // body is narrower than the core (0.6 against 0.625) and a crawling one
    // keeps its whole collider (`downed::CRAWL_EYE`). If crawling ever
    // shrinks the collider, this is the test that has to be argued again.
    const { assert!(crate::geometry::PLAYER_HEIGHT > 1.0, "a body shorter than a cell would crawl into a hollow log") };
    let hare = crate::animals::Species::Hare;
    assert!(fits_in_core(hare.width(), hare.height()), "a hare does not fit in a hollow log");
    let frog = crate::animals::Species::Frog;
    assert!(fits_in_core(frog.width(), frog.height()));
}

#[test]
fn a_hollow_log_lies_whatever_face_it_is_laid_on() {
    let held = hollow_log(BLOCK_LOG, Axis::X).unwrap();
    // On a floor, along the look: yaw nought looks along +x.
    assert_eq!(axis(placed(held, 0.0, (0, 1, 0))), Axis::X);
    assert_eq!(axis(placed(held, std::f32::consts::FRAC_PI_2, (0, 1, 0))), Axis::Z);
    assert_eq!(axis(placed(held, std::f32::consts::FRAC_PI_2, (0, -1, 0))), Axis::Z);
    // Against a wall, along the wall's normal, as a log is.
    assert_eq!(axis(placed(held, 0.0, (0, 0, 1))), Axis::Z);
    assert_eq!(axis(placed(held, std::f32::consts::FRAC_PI_2, (-1, 0, 0))), Axis::X);
}

#[test]
fn only_the_woods_a_hollow_log_is_found_in_make_one() {
    for log in WOODS {
        assert!(hollow_log(log, Axis::X).is_some());
        assert_eq!(hollow_log(log, Axis::Y), None, "a hollow log stood up");
    }
    assert_eq!(hollow_log(BLOCK_PINE_LOG, Axis::X), None);
    assert_eq!(hollow_log(BLOCK_SAXAUL_LOG, Axis::X), None);
    // The wood a log carries and the way it lies are separate bits.
    let birch_z = hollow_log(crate::types::BLOCK_BIRCH_LOG, Axis::Z).unwrap();
    assert_eq!(log_of(birch_z), crate::types::BLOCK_BIRCH_LOG);
    assert_eq!(axis(birch_z), Axis::Z);
    assert_eq!(axis(lying(birch_z, Axis::X)), Axis::X);
    assert_eq!(log_of(lying(birch_z, Axis::X)), crate::types::BLOCK_BIRCH_LOG);
}

#[test]
fn a_hollow_log_breaks_by_hand_quicker_than_a_fallen_trunk() {
    let hollow = crate::blocks::definition(BLOCK_HOLLOW_LOG);
    let trunk = crate::blocks::definition(BLOCK_LOG);
    assert_eq!(hollow.needs, crate::blocks::Tier::Hand);
    let hollow_s = hollow.hardness.expect("a hollow log comes apart");
    let trunk_s = trunk.felled.expect("a fallen trunk comes apart by hand");
    assert!(hollow_s < trunk_s, "a rotten log ({hollow_s} s) is no quicker than a sound one ({trunk_s} s)");
}
