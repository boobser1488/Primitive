use super::*;

const FACINGS: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

/// **Every cell of a hut names the same anchor and the same fifteen
/// cells**, whichever way it faces, and the mouth is the cell toward
/// whoever put it down -- `Facing::step` is toward the placer -- with the
/// anchor behind it, as a bed's head is behind its foot.
#[test]
fn every_cell_of_a_lean_to_names_the_same_anchor_and_the_mouth_faces_its_builder() {
    for facing in FACINGS {
        let anchor_at = (10, 4, -7);
        let all = cells(anchor_at, facing);
        let mut places: Vec<_> = all.iter().map(|&(at, _)| at).collect();
        places.sort();
        places.dedup();
        assert_eq!(places.len(), 15, "{facing:?}: two parts in one cell");
        for (at, id) in all {
            assert_eq!(anchor(at, id), anchor_at, "{facing:?}: {id:#x} lost its anchor");
            assert!(whole(at, id, |c| all.iter().find(|(p, _)| *p == c).map(|&(_, b)| b)), "{facing:?}");
            assert_eq!(partners(at, id).len(), 14);
        }
        let (mouth, foot) = all[0];
        let (dx, dz) = facing.step();
        assert_eq!(mouth, (anchor_at.0 + dx, anchor_at.1, anchor_at.2 + dz), "{facing:?}: the mouth is not toward the builder");
        assert_eq!(cells_from_mouth(mouth, facing), all);
        // ...and the two cells a body lies across are a bed's two halves.
        assert_eq!(crate::types::bed_partner(mouth, foot), Some((anchor_at, all[1].1)), "{facing:?}");
        assert!(is_bed_part(foot) && is_bed_part(all[1].1) && is_anchor(all[1].1));
        assert!(all[2..].iter().all(|&(_, id)| !is_bed_part(id) && !crate::types::is_bed(id)), "{facing:?}: a wall is a bed");
    }
}

/// Every cell's id is one the rules accept, so the anti-cheat and a
/// save take it -- and a part number that is no part is refused.
#[test]
fn every_part_of_a_lean_to_is_a_known_block_and_no_other_number_is() {
    for facing in FACINGS {
        for (_, id) in cells((0, 0, 0), facing) {
            assert!(crate::types::is_known_block(id), "{id:#x} is not a block");
        }
    }
    assert!(!crate::types::is_known_block(faced(BLOCK_LEAN_TO, Facing::East) | part_bits(15)));
}

/// **The hut is walked into, and the hollow in it is not**: every cell
/// that is thatch has something to stop a body, nothing stands outside
/// the hut's three by three, and over the middle of the bed there is a
/// cell of air up to the ridge at the mouth -- the inside a sleeper is
/// put down in and a player looks into.
#[test]
fn a_lean_to_is_solid_where_it_is_thatched_and_open_over_its_bed() {
    for facing in FACINGS {
        for (_, id) in cells((0, 0, 0), facing) {
            let (lo, hi) = extent(id).unwrap_or_else(|| panic!("{facing:?}: part {} collides as nothing", part_of(id)));
            for a in 0..3 {
                assert!(lo[a] >= -1e-4 && hi[a] <= 1.0 + 1e-4, "{facing:?}: part {} stands out of its cell: {lo:?}..{hi:?}", part_of(id));
            }
        }
        // Points over the middle of the bed, a hand over it, in the mouth
        // and in the anchor.
        for part in [0u8, 8] {
            let id = cell(facing, part);
            for point in [[0.5, 0.2, 0.25], [0.5, 0.2, 0.75], [0.25, 0.2, 0.5], [0.75, 0.2, 0.5]] {
                let mut inside = false;
                boxes(id, |lo, hi| inside |= (0..3).all(|a| lo[a] < point[a] && hi[a] > point[a]));
                assert!(!inside, "{facing:?}: the hollow over the bed of part {part} is solid at {point:?}");
            }
            // ...and nothing over the floor where the bed is drawn: a sleeper
            // is laid on `BED_TOP`, and a body walks over the boughs.
            let mut floor = false;
            boxes(id, |lo, hi| floor |= lo[1] <= 0.0 && hi[1] > 0.0 && lo[0] < 0.5 && hi[0] > 0.5 && lo[2] < 0.5 && hi[2] > 0.5);
            assert!(!floor, "{facing:?}: part {part} has something to trip on over its bed");
        }
    }
}

/// **A hut falls in to half of what it was built of**, whatever the
/// recipe comes to say: the remains were three sticks and four leaves of
/// six and eight, and a recipe that grew with the hut and remains that did
/// not would be a night's camp that got dearer by accident.
#[test]
fn a_fallen_lean_to_gives_back_half_of_what_it_took() {
    let recipe = crate::crafting::RECIPES
        .iter()
        .find(|r| r.output.0 == BLOCK_LEAN_TO)
        .expect("a lean-to is made somewhere");
    for &(block, count) in recipe.inputs {
        let back = crate::types::LEAN_TO_REMAINS.iter().find(|&&(b, _)| b == block).map_or(0, |&(_, n)| n);
        assert_eq!(back * 2, count, "{block}: {count} go in and {back} come back");
    }
    assert_eq!(crate::types::LEAN_TO_REMAINS.len(), recipe.inputs.len());
}

/// **A body stands upright under the canopy**, which is what the owner asked
/// of it ("под навесом можно стоять"): a player's whole collider, standing
/// on the floor anywhere across the standing room under the canopy,
/// meets no box of the hut -- in the cell's own boxes, every facing, so it is
/// the collider the game walks on that is asked and not the table.
///
/// It used to be the opposite test, `nobody_walks_upright_into_a_lean_to`:
/// the debris hut's hollow was a cell high at the mouth and the way in was
/// lying down.
#[test]
fn a_body_stands_upright_under_a_lean_to_canopy() {
    use crate::geometry::{PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
    for facing in FACINGS {
        let hut = cells((0, 0, 0), facing);
        let (dx, dz) = facing.step();
        let mouth = hut[0].0;
        // Standing places across between the posts, as the model is
        // written: seven eighths across.
        // ...and on the way in: from a step outside the mouth to the back
        // crossbar, a sixteenth at a time.
        let mut path = Vec::new();
        let mut along = 32.0 + 16.0 * PLAYER_HALF_WIDTH + 4.0;
        while along >= 14.0 + 16.0 * PLAYER_HALF_WIDTH {
            path.push(along);
            along -= 1.0;
        }
        for along in path {
            for across in [1.0 + 16.0 * PLAYER_HALF_WIDTH, 8.0, 15.0 - 16.0 * PLAYER_HALF_WIDTH] {
                // From the anchor's corner as written, to the world: the
                // mouth's cell is the written (0, 0, 1).
                let (wx, wz) = turn(quarters(facing), (across, along), 8.0);
                let anchor = (mouth.0 - dx, mouth.1, mouth.2 - dz);
                let feet = [anchor.0 as f32 + wx * T, 1e-3, anchor.2 as f32 + wz * T];
                let lo = [feet[0] - PLAYER_HALF_WIDTH, feet[1], feet[2] - PLAYER_HALF_WIDTH];
                let hi = [feet[0] + PLAYER_HALF_WIDTH, feet[1] + PLAYER_HEIGHT, feet[2] + PLAYER_HALF_WIDTH];
                for &((x, y, z), id) in &hut {
                    boxes(id, |a, b| {
                        let a = [a[0] + x as f32, a[1] + y as f32, a[2] + z as f32];
                        let b = [b[0] + x as f32, b[1] + y as f32, b[2] + z as f32];
                        let meets = (0..3).all(|k| a[k] < hi[k] - 1e-4 && b[k] > lo[k] + 1e-4);
                        assert!(!meets, "{facing:?}: a body standing at {feet:?} meets part {} at {a:?}..{b:?}", part_of(id));
                    });
                }
            }
        }
    }
}
