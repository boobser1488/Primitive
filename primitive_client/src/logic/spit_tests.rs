use super::*;
use primitive_shared::spit::{loaded, turned};

const CELL: Cell = (3, 70, 4);

/// A spit with a haunch on it, side `facing` down, as a chunk brings it.
fn a_spit(facing: u8) -> (Spits, BlockId) {
    let mut spits = Spits::default();
    let block = loaded(0, facing);
    spits.changed(CELL, primitive_shared::spit::BLOCK_SPIT, block);
    (spits, block)
}

fn angle(spits: &Spits) -> f32 {
    spits.drawn().next().map(|(_, _, a)| a).unwrap()
}

#[test]
fn a_turn_comes_round_a_quarter_and_stops_there_without_a_snap() {
    let (mut spits, block) = a_spit(0);
    let block = turned(block);
    spits.changed(CELL, loaded(0, 0), block);
    let facing = primitive_shared::spit::facing(block);
    let mut last = angle(&spits);
    let mut largest = 0.0f32;
    for _ in 0..120 {
        spits.advance(1.0 / 60.0, |_| Some(facing));
        let now = angle(&spits);
        largest = largest.max((now - last).abs());
        last = now;
    }
    let quarter = std::f32::consts::FRAC_PI_2;
    assert!((last - quarter).abs() < 0.01, "the piece came to {last}, not a quarter round");
    // A frame at sixty a second may carry it a sliver of the quarter, never
    // the whole of it at once.
    assert!(largest < quarter * 0.12, "a frame moved the piece {largest} radians");
    assert!(!spits.moving(|_| Some(facing)), "it went on moving once it was there");
}

#[test]
fn the_turn_leaves_rest_at_speed_nought_and_does_not_overshoot() {
    let (mut spits, block) = a_spit(0);
    let block = turned(block);
    spits.changed(CELL, loaded(0, 0), block);
    spits.advance(1.0 / 60.0, |_| Some(1));
    let first = angle(&spits);
    spits.advance(1.0 / 60.0, |_| Some(1));
    let second = angle(&spits) - first;
    assert!(first < second, "the first frame moved it further than the second: it jumped off the mark");
    let mut most = 0.0f32;
    for _ in 0..240 {
        spits.advance(1.0 / 60.0, |_| Some(1));
        most = most.max(angle(&spits));
    }
    assert!(most <= std::f32::consts::FRAC_PI_2 + 0.01, "it swung past the side to {most}");
}

#[test]
fn a_spit_turned_round_four_times_goes_forward_every_time() {
    let (mut spits, mut block) = a_spit(0);
    let mut travelled = 0.0;
    let mut last = angle(&spits);
    for _ in 0..4 {
        let was = block;
        block = turned(block);
        spits.changed(CELL, was, block);
        let facing = primitive_shared::spit::facing(block);
        for _ in 0..60 {
            spits.advance(1.0 / 60.0, |_| Some(facing));
            let now = angle(&spits);
            let step = (now - last).rem_euclid(std::f32::consts::TAU);
            assert!(step < 0.5, "the piece went backwards");
            travelled += step;
            last = now;
        }
    }
    assert!((travelled - std::f32::consts::TAU).abs() < 0.05, "four turns went {travelled} round");
}
