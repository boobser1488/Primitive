use super::*;
use crate::types::{BLOCK_AIR, BLOCK_LOG, BLOCK_STONE};

fn open(_: i32, _: i32, _: i32) -> Option<BlockId> {
    Some(BLOCK_AIR)
}

fn nobody(_: (f64, f64, f64), _: (f64, f64, f64)) -> Option<((), f32)> {
    None
}

#[test]
fn an_arrow_shot_level_comes_down_in_an_arc() {
    let mut flight = Flight::loose((0.0, 100.0, 0.0), (1.0, 0.0, 0.0), 36.0).unwrap();
    let mut heights = Vec::new();
    for _ in 0..30 {
        flight.fly(1.0 / 30.0, (0.0, 0.0), open, nobody);
        heights.push(flight.at.1);
    }
    assert!(flight.at.0 > 25.0, "a full draw went {} blocks in a second", flight.at.0);
    // It falls, and faster the longer it flies: an arc, not a slope.
    let early = heights[0] - heights[9];
    let late = heights[20] - heights[29];
    assert!(early > 0.0 && late > early * 2.0, "fell {early} early and {late} late");
}

#[test]
fn a_flight_is_the_same_flown_in_big_steps_or_small_ones() {
    let start = Flight::loose((0.5, 80.0, 0.5), (0.8, 0.3, 0.1), 40.0).unwrap();
    let (mut coarse, mut fine) = (start, start);
    coarse.fly(1.0, (0.3, -0.2), open, nobody);
    for _ in 0..144 {
        fine.fly(1.0 / 144.0, (0.3, -0.2), open, nobody);
    }
    let apart = ((coarse.at.0 - fine.at.0).powi(2) + (coarse.at.1 - fine.at.1).powi(2) + (coarse.at.2 - fine.at.2).powi(2)).sqrt();
    assert!(apart < 1e-3, "a server and a client disagree by {apart} blocks about one arrow");
}

#[test]
fn the_wind_carries_an_arrow_downwind_and_a_still_day_does_not() {
    let start = Flight::loose((0.0, 100.0, 0.0), (1.0, 0.1, 0.0), 36.0).unwrap();
    let (mut still, mut storm) = (start, start);
    still.fly(1.0, (0.0, 0.0), open, nobody);
    // A full storm blowing toward +z, across the shot.
    storm.fly(1.0, (0.0, 1.0), open, nobody);
    assert!(still.at.2.abs() < 1e-6, "a still day moved the arrow sideways");
    assert!(storm.at.2 > 1.0, "a storm across the shot moved it {} blocks", storm.at.2);
    assert!(storm.at.2 < 4.0, "a storm blew the arrow {} blocks off in a second", storm.at.2);
}

#[test]
fn an_arrow_stops_in_the_first_solid_block_with_its_point_in_it() {
    // A wall of logs at x = 10.
    let wall = |x: i32, _: i32, _: i32| Some(if x == 10 { BLOCK_LOG } else { BLOCK_AIR });
    let mut flight = Flight::loose((0.5, 50.5, 0.5), (1.0, 0.0, 0.0), 36.0).unwrap();
    let landed = flight.fly(2.0, (0.0, 0.0), wall, nobody);
    match landed {
        Some(Landed::Block { cell, at }) => {
            assert_eq!(cell.0, 10);
            assert!(at.0 > 10.0 && at.0 < 10.3, "the point is at {} and not just inside the wall", at.0);
        }
        other => panic!("the arrow went through a wall: {other:?}"),
    }
}

#[test]
fn a_body_in_front_of_a_wall_is_hit_before_the_wall() {
    let wall = |x: i32, _: i32, _: i32| Some(if x == 10 { BLOCK_STONE } else { BLOCK_AIR });
    let mut flight = Flight::loose((0.5, 50.5, 0.5), (1.0, 0.0, 0.0), 36.0).unwrap();
    let deer = |from, to| segment_meets_box(from, to, (6.0, 49.0, -0.5), (7.0, 52.0, 1.5)).map(|t| ("deer", t));
    match flight.fly(2.0, (0.0, 0.0), wall, deer) {
        Some(Landed::Body { what, at }) => {
            assert_eq!(what, "deer");
            assert!((at.0 - 6.0).abs() < 0.05, "struck the deer at {}", at.0);
        }
        other => panic!("the deer was not hit: {other:?}"),
    }
}

#[test]
fn an_arrow_into_nothing_is_given_up_on() {
    let mut flight = Flight::loose((0.0, 1000.0, 0.0), (0.0, 1.0, 0.0), 36.0).unwrap();
    let mut landed = None;
    for _ in 0..30 {
        if let Some(l) = flight.fly(1.0, (0.0, 0.0), open, nobody) {
            landed = Some(l);
            break;
        }
    }
    assert_eq!(landed, Some(Landed::Lost));
}

/// **An arrow shot at the sky comes back down and sticks in the
/// ground**, from the strongest bow at full draw, flown in a server's
/// twentieths of a second. It used to be given up on at four seconds,
/// at the top of its fall, and vanish in the air.
#[test]
fn an_arrow_shot_straight_up_comes_back_down_into_the_ground_it_was_shot_from() {
    // Stone up to y = 39, open air above it.
    let ground = |_: i32, y: i32, _: i32| Some(if y < 40 { BLOCK_STONE } else { BLOCK_AIR });
    for speed in [36.0, 48.0] {
        // Not quite plumb, the way a player aims at the sky.
        let mut flight = Flight::loose((0.5, 41.6, 0.5), (0.02, 1.0, 0.01), speed).unwrap();
        let mut highest = flight.at.1;
        let mut landed = None;
        for _ in 0..(20 * 30) {
            landed = flight.fly(1.0 / 20.0, (0.0, 0.0), ground, nobody);
            highest = highest.max(flight.at.1);
            if landed.is_some() {
                break;
            }
        }
        assert!(highest > 70.0, "a shot at the sky at {speed} only rose to {highest}");
        match landed {
            Some(Landed::Block { cell, at }) => {
                assert_eq!(cell.1, 39, "came down into {cell:?}");
                assert!(at.1 < 40.0, "the point is at {} and not in the ground", at.1);
                assert!(flight.age > LONGEST_FLIGHT.min(4.0), "came down after only {} seconds", flight.age);
            }
            other => panic!("an arrow shot up at {speed} never came down: {other:?} after {} s at {:?}", flight.age, flight.at),
        }
    }
}

#[test]
fn an_arrow_that_falls_out_of_the_bottom_of_the_world_is_given_up_on_there() {
    let mut flight = Flight::loose((0.0, 2.0, 0.0), (1.0, -1.0, 0.0), 36.0).unwrap();
    let landed = flight.fly(1.0, (0.0, 0.0), open, nobody);
    assert_eq!(landed, Some(Landed::Lost));
    assert!(flight.at.1 < FLOOR && flight.age < 0.5, "flew {} s to {:?}", flight.age, flight.at);
}

#[test]
fn a_turned_box_is_met_where_the_animal_is_turned() {
    // A box two long (along x at yaw 0) and half a block wide.
    let half = (0.25, 0.5, 1.0);
    let centre = (0.0, 0.0, 0.0);
    // A segment along z at x = 0.8: inside the long box at yaw 0...
    let hit = segment_meets_turned_box((0.8, 0.0, -3.0), (0.8, 0.0, 3.0), centre, 0.0, half);
    assert!(hit.is_some());
    // ...and past the end of it turned a quarter.
    let miss = segment_meets_turned_box((0.8, 0.0, -3.0), (0.8, 0.0, 3.0), centre, std::f32::consts::FRAC_PI_2, half);
    assert!(miss.is_none());
}
