//! The volume and its walks over stand-in blocks -- the game's own tests,
//! over its blocks and its shader, stay in the game's `lamp_shadow_tests.rs`.

use super::*;

const STONE: BlockId = 1;
const LEAVES: BlockId = 2;
const TABLE: BlockId = 3;
const HEARTH: BlockId = 4;
const BLAZE: BlockId = 5;

/// A stand-in game: stone stops everything, leaves the sun, a table asks the
/// map, a hearth is a fire of level fourteen, and a blaze glows without
/// casting -- what a game's classifier answers for its own blocks.
fn classify(block: BlockId) -> (u8, u8) {
    match block {
        STONE => (STOPS_ALL, 0),
        LEAVES => (STOPS_SUN, 0),
        TABLE => (ASKS_THE_MAP, 0),
        HEARTH => (0, 14),
        _ => (0, 0),
    }
}

/// One column of every kind at the volume's corner, stone at row 3 of the
/// column one along: what the gather has to put where.
fn sample(x: i32, z: i32, _y0: i32, out: &mut [BlockId]) {
    out.fill(AIR);
    match (x, z) {
        (0, 0) => {
            out[1] = HEARTH;
            out[2] = BLAZE;
            out[5] = LEAVES;
            out[9] = TABLE;
        }
        (1, 0) => out[3] = STONE,
        _ => {}
    }
}

#[test]
fn the_volume_holds_what_the_classifier_said_of_each_cell_and_no_more() {
    let volume = Volume::gather_with([0, 0, 0], classify, sample);
    let at = |x: usize, y: usize, z: usize| volume.cells[x + SIDE * (y + SIDE * z)];
    assert_eq!(at(0, 5, 0), STOPS_SUN);
    assert_eq!(at(0, 9, 0), ASKS_THE_MAP);
    assert_eq!(at(1, 3, 0), STOPS_ALL);
    assert_eq!(volume.cells.iter().filter(|&&c| c != 0).count(), 3, "something nobody classified casts");
    // The hearth is a fire; the blaze, which the classifier gave no level,
    // is not -- a wildfire lights through the flood fill and casts nothing.
    assert_eq!(volume.lamps, vec![Lamp { cell: [0, 1, 0], level: 14 }]);
    assert_eq!(volume.top, 9);
    assert_eq!((volume.heights[0], volume.lows[0]), (10, 6), "the column's highest and lowest casters");
    assert_eq!((volume.heights[1], volume.lows[1]), (4, 4));
}

/// The uniform hands the nearest fires first, as many as the row asks for,
/// and the sun's flag whatever the count -- the Hard step's walk toward the
/// sun reads this volume with the fires' shadows off.
#[test]
fn the_uniform_hands_the_nearest_fires_the_row_asks_for_and_always_the_sun_s_grid() {
    let volume = Volume::gather_with([0, 0, 0], |b| if b == HEARTH { (0, 10) } else { (0, 0) }, |x, z, _, out: &mut [BlockId]| {
        out.fill(AIR);
        if z == 0 && x < 6 {
            out[0] = HEARTH;
        }
    });
    let eye = Vec3::new(5.5, 0.5, 0.5);
    let few = volume.uniform(eye, Vec3::ZERO, FireShadows::Few);
    assert_eq!(few.volume[3], 4.0);
    let xs: Vec<f32> = few.lamps[..4].iter().map(|l| l[0]).collect();
    assert_eq!(xs, [5.5, 4.5, 3.5, 2.5], "not nearest first");
    let off = volume.uniform(eye, Vec3::ZERO, FireShadows::Off);
    assert_eq!(off.volume[3], 0.0);
    assert_eq!(off.grid[0], 1.0, "fires off took the sun's walk away");
}

#[test]
fn the_volume_is_taken_again_only_when_the_eye_has_walked_off_its_middle_or_it_is_stale() {
    let eye = glam::DVec3::new(100.2, 70.0, -40.7);
    let corner = corner_for(eye);
    assert_eq!(needs_new(None, false, eye), Some(corner));
    assert_eq!(needs_new(Some(corner), false, eye + glam::DVec3::new(RECENTRE_AFTER as f64, 0.0, 0.0)), None);
    assert!(needs_new(Some(corner), false, eye + glam::DVec3::new(RECENTRE_AFTER as f64 + 1.0, 0.0, 0.0)).is_some());
    assert_eq!(needs_new(Some(corner), true, eye), Some(corner));
}
