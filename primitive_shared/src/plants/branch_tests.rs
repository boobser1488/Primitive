use super::*;
use crate::types::{branch, BLOCK_AIR, BLOCK_DIRT, BLOCK_LEAVES};

/// A knot, a limb and a trunk foot, each with the wood a player sees.
#[test]
fn a_piece_of_branch_is_a_post_along_its_wood_and_an_arm_to_each_neighbour() {
    // Joined to nothing: a knot, as wide as it is, in the middle.
    let knot: Vec<WoodBox> = wood_boxes(branch(4), joins(|_, _, _| BLOCK_AIR)).collect();
    assert_eq!(knot.len(), 1);
    assert_eq!(knot[0].bounds(), ([6.0 / 16.0; 3], [10.0 / 16.0; 3]));

    // A limb along x between two thicker pieces: one bar from face to face.
    let limb = |dx: i32, dy: i32, dz: i32| if dy == 0 && dz == 0 && dx != 0 { branch(12) } else { BLOCK_AIR };
    let bar: Vec<WoodBox> = wood_boxes(branch(8), joins(limb)).collect();
    assert_eq!(bar.len(), 1, "a straight limb grew arms: {bar:?}");
    assert_eq!(bar[0].bounds(), ([0.0, 0.25, 0.25], [1.0, 0.75, 0.75]));

    // A trunk's foot on dirt with a twig out of its side: the post stands
    // on the floor, and the arm is the twig's width, not the trunk's.
    let foot = |dx: i32, dy: i32, dz: i32| match (dx, dy, dz) {
        (0, -1, 0) => BLOCK_DIRT,
        (0, 1, 0) => branch(10),
        (1, 0, 0) => branch(2),
        _ => BLOCK_AIR,
    };
    let boxes: Vec<WoodBox> = wood_boxes(branch(12), joins(foot)).collect();
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].bounds(), ([2.0 / 16.0, 0.0, 2.0 / 16.0], [14.0 / 16.0, 1.0, 14.0 / 16.0]));
    assert_eq!(boxes[1].from, [14.0, 7.0, 7.0]);
    assert_eq!(boxes[1].to, [16.0, 9.0, 9.0]);
}

#[test]
fn a_twig_snaps_in_a_bare_hand_quicker_than_leaves_strip_and_a_bough_does_not() {
    // "возможность ломать тонкие ветки руками".
    use crate::types::{break_seconds, break_seconds_with, BLOCK_STICK};
    let leaves = break_seconds(BLOCK_LEAVES).expect("leaves come away by hand");
    for width in [2, 4, 6] {
        let twig = branch(width);
        let seconds = break_seconds_with(twig, None).unwrap_or_else(|| panic!("a twig {width} wide refused a bare hand"));
        // In the table's own units: `types::work_slowdown` charges a
        // branch three times and a leaf twice, on the player's word,
        // and what this test holds is the table's ordering under it.
        let table = seconds / crate::types::work_slowdown(twig);
        let leaves_table = leaves / crate::types::work_slowdown(BLOCK_LEAVES);
        assert!(table < leaves_table, "a twig {width} wide took {table}s by hand in the table, longer than leaves ({leaves_table}s)");
        assert_eq!(crate::blocks::definition(twig).drop, Some(BLOCK_STICK), "a twig gave something but a stick");
    }
    assert_eq!(break_seconds_with(branch(8), None), None, "a bough came apart in a bare hand");
}

#[test]
fn a_stem_under_leaves_runs_up_into_them() {
    let stem = |dx: i32, dy: i32, dz: i32| match (dx, dy, dz) {
        (0, -1, 0) => BLOCK_DIRT,
        (0, 1, 0) => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    };
    let boxes: Vec<WoodBox> = wood_boxes(branch(4), joins(stem)).collect();
    assert_eq!(boxes[0].bounds().1[1], 1.0, "the stem stopped short of the leaves over it");
}

#[test]
fn no_box_of_wood_leaves_its_own_cell() {
    // What lets the collider look no further than the cells a body spans
    // for a tree. Every width, every combination of the six joins.
    for width in (2..=16).step_by(2) {
        for mask in 0u32..64 {
            let near = |dx: i32, dy: i32, dz: i32| {
                let face = STEPS.iter().position(|&s| s == (dx, dy, dz));
                match face {
                    Some(face) if mask & (1 << face) != 0 => branch(((face as u8 + 1) * 2).min(16)),
                    _ => BLOCK_AIR,
                }
            };
            for wood in wood_boxes(branch(width), joins(near)) {
                let (min, max) = wood.bounds();
                for a in 0..3 {
                    assert!(min[a] >= 0.0 && max[a] <= 1.0 && min[a] <= max[a], "{wood:?} left its cell");
                }
            }
        }
    }
}
