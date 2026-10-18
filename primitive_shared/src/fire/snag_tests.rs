use super::*;

/// Feet on a grove's spacing: a tree every three cells, eighty of them.
fn grove() -> Vec<Cell> {
    (0..10).flat_map(|i| (0..8).map(move |j| (i * 3 - 14, 20, j * 3 + 5))).collect()
}

#[test]
fn the_same_foot_has_the_same_fate_however_often_it_is_asked() {
    for foot in grove() {
        for height in [3, 7, 12, 20] {
            assert_eq!(fate(foot, height), fate(foot, height), "{foot:?} changed its mind");
            assert_eq!(stubs(foot, height), stubs(foot, height), "{foot:?} grew other branches");
        }
    }
}

/// **A burnt grove is a mess of heights, sides and fates**: about two trees
/// in five down, every side fallen to, and the snags at many heights from
/// two fifths of the tree to all of it -- not the field of equal poles the
/// owner saw ("палки из кубов").
#[test]
fn a_burnt_grove_falls_every_way_and_stands_at_every_height() {
    let height = 12;
    let feet = grove();
    let mut fallen = 0;
    let mut sides = std::collections::HashSet::new();
    let mut keeps = std::collections::HashSet::new();
    for &foot in &feet {
        match fate(foot, height) {
            Fate::Falls { stump, toward } => {
                fallen += 1;
                sides.insert(toward);
                assert!((1..=2).contains(&stump), "{foot:?} left a stump of {stump}");
            }
            Fate::Snaps { keep, toward } => {
                sides.insert(toward);
                assert!(
                    keep as f32 >= KEEP_LEAST * height as f32 - 0.5 && keep <= height,
                    "{foot:?} kept {keep} of {height}"
                );
                keeps.insert(keep);
            }
        }
    }
    let share = fallen as f32 / feet.len() as f32;
    assert!((0.28..=0.52).contains(&share), "{fallen} of {} fell", feet.len());
    assert_eq!(sides.len(), 4, "the grove fell only {sides:?}");
    assert!(keeps.len() >= 5, "the snags stand at only {keeps:?}");
}

/// No rows: along one line of trees a cell apart and three apart, the fates
/// and the sides are not all one.
#[test]
fn neighbours_in_a_row_do_not_share_a_fate() {
    for spacing in [1, 3] {
        let row: Vec<Fate> = (0..8).map(|i| fate((i * spacing, 30, 7), 10)).collect();
        let falls = row.iter().filter(|f| matches!(f, Fate::Falls { .. })).count();
        assert!(falls > 0 && falls < row.len(), "a row {spacing} apart all went one way: {row:?}");
        let sides: std::collections::HashSet<(i32, i32)> = row
            .iter()
            .map(|f| match *f {
                Fate::Falls { toward, .. } | Fate::Snaps { toward, .. } => toward,
            })
            .collect();
        assert!(sides.len() >= 3, "a row {spacing} apart leans only {sides:?}");
    }
}

#[test]
fn a_trunk_too_short_to_break_stands_as_it_is() {
    for foot in grove() {
        for height in 0..SHORTEST {
            assert!(matches!(fate(foot, height), Fate::Snaps { keep, .. } if keep == height));
            assert!(stubs(foot, height).is_empty());
        }
    }
}

/// The bare branches are a few, at different heights between a third of
/// the snag and two under its top, never one straight over another.
#[test]
fn a_snag_stands_with_two_to_four_branches_at_different_heights() {
    for foot in grove() {
        for keep in [3, 5, 8, 12, 18] {
            let found = stubs(foot, keep);
            assert!((1..=4).contains(&found.len()), "{foot:?} keep {keep}: {found:?}");
            if keep >= 6 {
                assert!(found.len() >= 2, "a snag of {keep} at {foot:?} has one branch: {found:?}");
            }
            for (i, s) in found.iter().enumerate() {
                let top = if keep >= 5 { keep - 2 } else { keep - 1 };
                assert!(s.level >= 2 && s.level <= top, "a branch at level {} of {keep}", s.level);
                assert!((1..=2).contains(&s.reach));
                for t in &found[i + 1..] {
                    assert_ne!(s.level, t.level, "two branches out of one cell: {found:?}");
                    assert!(
                        !(s.side == t.side && (s.level - t.level).abs() <= 1),
                        "a ladder of branches: {found:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_burnt_conifer_tapers_from_fourteen_at_the_foot_to_eight_at_the_top() {
    for keep in 1..20 {
        assert_eq!(trunk_width(1, keep), 14);
        if keep > 1 {
            assert_eq!(trunk_width(keep, keep), 8, "keep {keep}");
        }
        for level in 2..=keep {
            assert!(trunk_width(level, keep) <= trunk_width(level - 1, keep), "keep {keep} widens at {level}");
            assert_eq!(trunk_width(level, keep) % 2, 0);
        }
    }
}

/// A branch is charred wood of the right widths, joined face to face out of
/// the trunk: thick where it leaves it, and its end turned up when it rises.
#[test]
fn a_bare_branch_leaves_the_trunk_thick_and_is_joined_face_to_face() {
    use crate::types::{block_kind, branch_width, BLOCK_CHARRED_BOUGH, BLOCK_CHARRED_TWIG};
    let from = (4, 30, -2);
    let stub = Stub { level: 4, side: (0, 1), reach: 2, rises: true };
    let cells = stub_cells(from, stub, 14);
    assert_eq!(cells.iter().map(|c| c.0).collect::<Vec<_>>(), vec![(4, 30, -1), (4, 30, 0), (4, 31, 0)]);
    assert_eq!(block_kind(cells[0].1), BLOCK_CHARRED_BOUGH);
    assert_eq!(branch_width(cells[0].1), Some(8));
    for &(_, piece) in &cells[1..] {
        assert_eq!(block_kind(piece), BLOCK_CHARRED_TWIG);
        assert_eq!(branch_width(piece), Some(4));
    }
    let thin = stub_cells(from, Stub { reach: 1, rises: false, ..stub }, 10);
    assert_eq!(thin.len(), 1);
    assert_eq!(branch_width(thin[0].1), Some(6));
}
