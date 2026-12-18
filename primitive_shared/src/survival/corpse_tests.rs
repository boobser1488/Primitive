use super::*;
use crate::types::{is_known_block, BLOCK_AIR, BLOCK_DIRT, BLOCK_STONE, BLOCK_WATER, VARIANT_SHIFT};

/// Every way a body lies comes back out of its block, cut or whole, and is a
/// block the anti-cheat and a save believe in.
#[test]
fn every_way_a_body_lies_is_written_into_its_block_and_read_back() {
    for lie in Lie::ALL {
        for cuts in 0..3 {
            let body = with_lie(BLOCK_CORPSE | (cuts << VARIANT_SHIFT), lie);
            assert_eq!(lie_of(body), lie);
            assert_eq!(block_kind(body), BLOCK_CORPSE);
            assert_eq!(crate::animals::butchering_stage(body), usize::from(cuts), "the lie ate the cuts");
            assert!(is_known_block(body), "{lie:?} cut {cuts} times is an id the anti-cheat refuses");
        }
    }
    assert_eq!(lie_of(BLOCK_CORPSE), Lie::ALL[0], "a body from an old world lies some other way");
}

/// **A body's box holds the middle of its cell and stands out of it no
/// further than a collider looks** (`geometry::BOX_OVERHANG`): the cell is
/// what is broken, opened and saved, and a box past the ring is a body a
/// player walks into from a cell nobody asks about.
#[test]
fn a_bodys_box_holds_its_cell_middle_and_stays_within_the_ring() {
    let reach = crate::geometry::BOX_OVERHANG;
    for lie in Lie::ALL {
        let (min, max) = lie_box(lie);
        for axis in [0, 2] {
            assert!(min[axis] < 0.5 && max[axis] > 0.5, "lying {lie:?}, the box {min:?}..{max:?} misses the cell's middle");
            assert!(min[axis] >= -reach - 1e-4 && max[axis] <= 1.0 + reach + 1e-4, "lying {lie:?}, the box reaches {min:?}..{max:?}");
        }
        assert_eq!(min[1], 0.0, "lying {lie:?}, the box is not on the floor");
        // Stood on at a step, however high the figure is outlined: a body
        // along a tunnel two high is stepped over, not a door.
        let (foot, top) = lie_collider(lie);
        assert!(top[1] <= crate::geometry::PLAYER_STEP_HEIGHT && top[1] <= max[1], "lying {lie:?}, the body is stood on at {}", top[1]);
        assert_eq!((foot, [top[0], top[2]]), (min, [max[0], max[2]]), "lying {lie:?}, the body is walked into where it is not drawn");
        // ...and the long way is the way the head points.
        let long = if lie.quarter % 2 == 0 { 0 } else { 2 };
        assert!(max[long] - min[long] > 1.5 * (max[2 - long] - min[2 - long]), "lying {lie:?}, the box is not along the figure");
    }
}

/// A little world round a body's cell at the origin: ground under every column
/// at -1, and whatever `put` stands at the body's height.
fn world(put: &'static [((i32, i32, i32), crate::types::BlockId)]) -> impl Fn(i32, i32, i32) -> crate::types::BlockId {
    move |x, y, z| {
        if let Some(&(_, block)) = put.iter().find(|(at, _)| *at == (x, y, z)) {
            return block;
        }
        if y < 0 {
            BLOCK_DIRT
        } else {
            BLOCK_AIR
        }
    }
}

/// On open ground a body lies across the middle of its cell, the way the
/// player faced, to the nearest quarter.
#[test]
fn on_open_ground_a_body_lies_the_way_its_player_faced() {
    for (yaw, quarter) in [(0.1f32, 0u8), (1.5, 1), (3.0, 2), (-1.4, 3), (5.0, 3)] {
        assert_eq!(choose(yaw, ground_round(world(&[]))), Lie { quarter, flush: false }, "facing {yaw}");
    }
}

/// **A body never lies into a wall it can lie along instead**: with stone at
/// one end of the way the player faced it turns to the open way, and with a
/// tunnel one wide it lies along the tunnel -- its feet against the end, if
/// the tunnel ends.
#[test]
fn a_body_does_not_lie_into_a_wall() {
    // A wall to the +x of where they died, facing it.
    let lie = choose(0.0, ground_round(world(&[((1, 0, 0), BLOCK_STONE), ((1, 0, 1), BLOCK_STONE), ((1, 0, -1), BLOCK_STONE)])));
    let (min, max) = lie_box(lie);
    assert!(max[0] <= 1.0 + 1e-4, "facing a wall, the body lies {lie:?} into it: {min:?}..{max:?}");
    // The dead end of a tunnel running along z, closed at +z.
    const END: &[((i32, i32, i32), crate::types::BlockId)] = &[
        ((-1, 0, -2), BLOCK_STONE), ((-1, 0, -1), BLOCK_STONE), ((-1, 0, 0), BLOCK_STONE), ((-1, 0, 1), BLOCK_STONE),
        ((1, 0, -2), BLOCK_STONE), ((1, 0, -1), BLOCK_STONE), ((1, 0, 0), BLOCK_STONE), ((1, 0, 1), BLOCK_STONE),
        ((0, 0, 1), BLOCK_STONE),
    ];
    let lie = choose(0.0, ground_round(world(END)));
    let (min, max) = lie_box(lie);
    assert!(
        min[0] >= -1e-4 && max[0] <= 1.0 + 1e-4 && max[2] <= 1.0 + 1e-4,
        "at the end of a tunnel the body lies {lie:?} into its walls: {min:?}..{max:?}"
    );
}

/// In water a body lies on the bed as it does on a field: water is no wall
/// and no hole.
#[test]
fn a_body_on_the_bed_of_a_pool_lies_the_way_its_player_faced() {
    const POOL: &[((i32, i32, i32), crate::types::BlockId)] = &[
        ((0, 0, 0), BLOCK_WATER), ((1, 0, 0), BLOCK_WATER), ((-1, 0, 0), BLOCK_WATER), ((0, 0, 1), BLOCK_WATER), ((0, 0, -1), BLOCK_WATER),
        ((2, 0, 0), BLOCK_WATER), ((-2, 0, 0), BLOCK_WATER),
    ];
    assert_eq!(choose(0.0, ground_round(world(POOL))), Lie { quarter: 0, flush: false });
}

/// **A body lies on the highest ground under it, never in it**: across a dip a
/// quarter deep and one cell wide it lies on the rims, and along a slope it
/// lies across the slope's own cell rather than with its head in the step up.
#[test]
fn a_body_rests_on_the_highest_ground_under_it() {
    use crate::dig::lowered;
    use crate::types::BLOCK_GRASS;
    // A dip: the body's own column three quarters high, every other whole.
    const DIP: &[((i32, i32, i32), crate::types::BlockId)] = &[];
    let dip = |x: i32, y: i32, z: i32| if (x, y, z) == (0, -1, 0) { lowered(BLOCK_GRASS, 3) } else { world(DIP)(x, y, z) };
    for lie in Lie::ALL {
        assert_eq!(rest_drop(lie, ground_round(dip)), 0.0, "lying {lie:?} across a dip, the body went down into it");
    }
    // A slope down toward -x, a quarter a column: the body's column half high.
    let slope = |x: i32, y: i32, _: i32| match (x, y) {
        (_, y) if y >= 0 => BLOCK_AIR,
        (_, y) if y < -1 => BLOCK_DIRT,
        (x, _) if x <= -1 => lowered(BLOCK_GRASS, 1),
        (0, _) => lowered(BLOCK_GRASS, 2),
        (1, _) => lowered(BLOCK_GRASS, 3),
        _ => BLOCK_GRASS,
    };
    let lie = choose(0.0, ground_round(slope));
    let rest = rest_drop(lie, ground_round(slope));
    assert!(rest > 0.0, "on a slope the body lies {lie:?} at its cell's floor, over a step it went into");
    let (min, max) = lie_box(lie);
    assert!(min[0] >= -1.0 && max[0] <= 1.0 + 1e-4, "on a slope the body lies {lie:?} into the step up: {min:?}..{max:?}");
}