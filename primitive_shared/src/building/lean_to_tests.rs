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
            let mut bed = false;
            boxes(id, |lo, hi| bed |= lo[1] <= 0.0 && (hi[1] - BED_TOP).abs() < 1e-4 && lo[0] < 0.5 && hi[0] > 0.5);
            assert!(bed, "{facing:?}: part {part} has no bed to lie on");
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

/// **The hollow at the mouth is lower than a body**, which is what makes
/// the inside a place to sleep and not a room: a player walking at the
/// mouth is stopped there, whichever way it faces.
#[test]
fn nobody_walks_upright_into_a_lean_to() {
    let tallest_gap = SLICES.iter().map(|s| s.hollow).fold(0.0, f32::max) * T;
    assert!(tallest_gap < crate::geometry::PLAYER_HEIGHT, "the hollow is {tallest_gap} high");
    assert!(tallest_gap > 0.8, "the hollow is too low to lie in: {tallest_gap}");
}
