use super::*;

/// "Опунцию можно ставить друг на друга": a pad goes into sand and sandy
/// soil, and not onto a clump of any stage or its tree's wood -- while the
/// plant itself still stands on both (`types::can_grow_on`), so a stand
/// that grew or was generated stays where it is.
#[test]
fn a_pad_is_planted_in_the_ground_and_never_stacked_on_the_plant() {
    use crate::types::{can_grow_on, BLOCK_SAND, BLOCK_SANDY_SOIL};
    for under in [BLOCK_SAND, BLOCK_SANDY_SOIL] {
        assert!(can_grow_on(CUTTING, under) && !refuses_planting_on(CUTTING, under));
    }
    for stage in Stage::ALL {
        let clump = at_stage(stage);
        assert!(refuses_planting_on(CUTTING, clump), "a pad was stacked on a {stage:?} clump");
    }
    assert!(refuses_planting_on(CUTTING, wood(14)), "a pad was pushed into a trunk");
    assert!(can_grow_on(at_stage(Stage::Grown), at_stage(Stage::Grown)), "a grown stand no longer stands");
    assert!(!refuses_planting_on(crate::types::BLOCK_TALL_GRASS, at_stage(Stage::Grown)));
}

/// A crown's outline is a box round pieces that are really there, and its
/// body the knot on its trunk inside its own cell -- never the shrub's fan
/// a crowned clump does not draw.
#[test]
fn a_crowns_body_is_inside_its_cell_and_its_extent_is_its_pieces() {
    for stage in [1, 2, 3, GIANT] {
        let cells = tree_cells(stage, 0, |_, _| 0).unwrap();
        let top = cells.iter().filter(|(_, id)| crate::types::is_branch(*id)).max_by_key(|((_, y, _), _)| *y).unwrap().1;
        let size = crown_size(top).expect("a trunk with no crown");
        let (min, max) = crown_body(top).unwrap();
        assert!((0..3).all(|k| min[k] >= 0.0 && max[k] <= 1.0 && max[k] > min[k]), "stage {stage}: {min:?}..{max:?}");
        for cell in [(0, 60, 0), (5, 64, -3), (-11, 70, 9)] {
            let id = at_stage(Stage::Grown);
            let (lo, hi) = crown_extent(id, cell, size).expect("a crown with no pieces");
            assert!(hi[0] - lo[0] > 0.5 && hi[1] - lo[1] > 0.5, "size {size}: a crown {lo:?}..{hi:?}");
            // The knot is on wood the crown draws: a limb leaves through it.
            let touches = crown_boxes(id, cell, size).any(|(a, b)| (0..3).all(|k| a[k] <= max[k] && b[k] >= min[k]));
            assert!(touches, "stage {stage} at {cell:?}: the knot touches nothing the crown draws");
        }
    }
    assert_eq!(crown_body(crate::types::BLOCK_SAND), None);
}

fn every_cell() -> impl Iterator<Item = (i32, i32, i32)> {
    (0..8).map(|i| (i * 7 - 20, 40 + i, 3 - i * 5))
}

#[test]
fn every_old_cactus_is_a_grown_clump_and_every_stage_reads_back() {
    // The migration is the encoding: a save from before the opuntia
    // holds the bare id, and it must read as a clump and not as nothing.
    assert_eq!(stage(BLOCK_CACTUS), Some(Stage::Grown));
    for s in Stage::ALL {
        assert_eq!(stage(at_stage(s)), Some(s));
    }
    assert_eq!(stage(BLOCK_CACTUS | (6 << VARIANT_SHIFT)), None, "a variant no stage spends");
    assert_eq!(stage(crate::types::BLOCK_SAND), None);
}

#[test]
fn a_clump_grows_a_pad_at_a_time_then_flowers_then_fruits_and_waits() {
    let mut id = CUTTING;
    let mut seen = vec![stage(id).unwrap()];
    while let Some(after) = next(id) {
        id = after;
        seen.push(stage(id).unwrap());
    }
    assert_eq!(
        seen,
        [Stage::Cutting, Stage::Pair, Stage::Young, Stage::Grown, Stage::Flowering, Stage::Fruiting]
    );
    let pads: Vec<u8> = seen.iter().map(|s| s.pads()).collect();
    assert!(pads.windows(2).all(|w| w[0] <= w[1]), "a pad went missing as it grew: {pads:?}");
}

/// Every way a clump is drawn: on the ground or on another, with one on
/// it or not.
const PLACES: [(bool, bool); 4] = [(true, false), (true, true), (false, false), (false, true)];

#[test]
fn every_piece_of_every_clump_is_whole_texels_inside_its_cell_and_the_fan_over_it() {
    // "Всё должно быть воксельным": a pad's edge falls on texel edges, and
    // nothing stands out of the cell's sides or further over its top than
    // `OVER_THE_TOP`.
    for s in Stage::ALL {
        for (rooted, crowned) in PLACES {
            for cell in every_cell() {
                let drawn = pieces(at_stage(s), cell, rooted, crowned).into_iter().map(|p| (p, 0.0));
                let _ = crowned;
                let crowns = (0..=4).flat_map(|size| crown_pieces(at_stage(s), cell, size)).map(|p| (p, true));
                for (p, crown) in drawn.map(|(p, _)| (p, false)).chain(crowns) {
                    for (k, (from, to)) in p.from.into_iter().zip(p.to).enumerate() {
                        let (floor, ceiling) = match (k, crown) {
                            (1, false) => (0.0, 16.0 + OVER_THE_TOP),
                            (1, true) => (0.0, 16.0 + CROWN_TOP),
                            (_, false) => (0.0, 16.0),
                            (_, true) => (-CROWN_SIDE, 16.0 + CROWN_SIDE),
                        };
                        assert!(from.fract() == 0.0 && to.fract() == 0.0, "{s:?} {p:?} off the grid");
                        assert!(from >= floor && to <= ceiling, "{s:?} {p:?} out of its cell");
                        assert!(to - from >= 1.0, "{s:?} {p:?} thinner than a texel");
                    }
                }
            }
        }
    }
}

/// The middle of a cell's floor, two texels square: where every clump's
/// foot stands, whichever way its cell turns it.
fn on_the_middle(p: &Piece) -> bool {
    p.from[0] <= 7.0 && p.to[0] >= 9.0 && p.from[2] <= 7.0 && p.to[2] >= 9.0
}

#[test]
fn every_clump_stands_on_the_floor_of_its_cell_from_every_turn_with_no_gap_under_it() {
    // "The lowest pad may hover above the sand": the foot of a clump --
    // its stem, or its first pad's narrow joint -- starts at the floor of
    // the cell and covers the middle of it, in all four turns. The sand's
    // top is the floor.
    for s in Stage::ALL {
        for (rooted, crowned) in PLACES {
            for cell in every_cell() {
                let ps = pieces(at_stage(s), cell, rooted, crowned);
                let lowest = ps.iter().map(|p| p.from[1]).fold(f32::MAX, f32::min);
                assert_eq!(lowest, 0.0, "{s:?} at {cell:?} hovers {lowest} texels over its floor");
                assert!(
                    ps.iter().any(|p| p.from[1] == 0.0 && on_the_middle(p)),
                    "{s:?} at {cell:?} stands off the middle of its floor"
                );
            }
        }
    }
}

#[test]
fn a_clump_with_one_on_it_reaches_over_its_top_to_the_foot_of_that_one() {
    // What keeps a stand of three cells one plant: the clump above stands
    // on the middle of this cell's top, and a pad of this one reaches over
    // the top and meets that middle edge to edge, whichever way either
    // cell is turned.
    let meets = |p: &Piece| {
        let over = |lo: f32, hi: f32| lo < 9.0 && hi > 7.0;
        let touch = |lo: f32, hi: f32| hi == 7.0 || lo == 9.0;
        p.to[1] > 16.0
            && p.from[1] < 17.0
            && ((over(p.from[0], p.to[0]) && (over(p.from[2], p.to[2]) || touch(p.from[2], p.to[2])))
                || (over(p.from[2], p.to[2]) && touch(p.from[0], p.to[0])))
    };
    for s in [Stage::Grown, Stage::Flowering, Stage::Fruiting] {
        for (cell, rooted) in every_cell().zip([true, false].into_iter().cycle()) {
            let ps = pieces(at_stage(s), cell, rooted, true);
            assert!(ps.iter().any(|p| p.matter == Matter::Pad && meets(p)), "{s:?} at {cell:?} has no rim for the clump above");
        }
    }
}

#[test]
fn fruit_and_flowers_are_on_the_rims_only_in_their_season() {
    for s in Stage::ALL {
        let ps = pieces(at_stage(s), (1, 2, 3), true, false);
        let fruit = ps.iter().filter(|p| p.matter == Matter::Fruit).count();
        let flowers = ps.iter().filter(|p| p.matter == Matter::Flower).count();
        assert_eq!(fruit > 0, s == Stage::Fruiting, "{s:?}");
        assert_eq!(flowers > 0, s == Stage::Flowering, "{s:?}");
    }
    assert_eq!(
        pieces(at_stage(Stage::Fruiting), (1, 2, 3), true, false).iter().filter(|p| p.matter == Matter::Fruit).count(),
        usize::from(FRUIT_ON_A_CLUMP),
        "the drawing and the pick disagree about how many fruit there are"
    );
}

#[test]
fn no_two_pieces_of_a_clump_share_a_face_plane_where_they_overlap() {
    // Two faces in one plane looking the same way, over the same patch,
    // are two surfaces the depth buffer cannot tell apart: the clump
    // would shimmer where a pad crosses another or a fruit sits on a rim.
    // Upright faces only: a level face two pieces share is always a pad's
    // foot on a row of the pad under it, with that row's solid below it,
    // where nothing can see either face.
    for s in Stage::ALL {
        for (rooted, crowned) in PLACES {
            // A shrub's clump, and the same clump as a crown on wood.
            let crowns = (0..=4).map(|size| crown_pieces(at_stage(s), (5, 9, -4), size));
            for ps in std::iter::once(pieces(at_stage(s), (5, 9, -4), rooted, crowned)).chain(crowns) {
                for (i, a) in ps.iter().enumerate() {
                    for b in &ps[i + 1..] {
                        for k in [0, 2] {
                            let (u, v) = ((k + 1) % 3, (k + 2) % 3);
                            let overlap = |p: usize| a.from[p].max(b.from[p]) < a.to[p].min(b.to[p]);
                            if !(overlap(u) && overlap(v)) {
                                continue;
                            }
                            let clash = a.from[k] == b.from[k] || a.to[k] == b.to[k];
                            assert!(!clash, "{s:?} crowned {crowned}: {a:?} and {b:?} share a plane on axis {k} (rooted {rooted})");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_planted_pad_is_always_a_cutting_whatever_the_client_named() {
    for s in Stage::ALL {
        assert_eq!(as_planted(at_stage(s)), CUTTING);
    }
    assert_eq!(as_planted(crate::types::BLOCK_SAND), crate::types::BLOCK_SAND);
}

#[test]
fn the_body_of_a_clump_is_narrower_than_its_cell_and_as_tall_as_its_pads() {
    for s in Stage::ALL {
        for cell in every_cell() {
            let (lo, hi) = body(at_stage(s), cell);
            assert!(lo[1] == 0.0 && hi[1] <= 1.0);
            assert!((hi[0] - lo[0]) * (hi[2] - lo[2]) < 1.0, "{s:?}: a clump that is its whole cell");
        }
    }
}

// ---- the tree ----

fn flat(_: i32, _: i32) -> i32 {
    0
}

fn map_of(cells: &[TreeCell]) -> std::collections::HashMap<(i32, i32, i32), BlockId> {
    // Later cells win, as they do when a tree is written: wood over pad.
    cells.iter().copied().collect()
}

#[test]
fn every_stage_of_the_tree_is_told_apart_by_its_stem_and_only_the_last_is_grown() {
    // The server reads a young tree's stage off its stem alone
    // (`worldgen::stem_of`) and calls a tree grown at a foot of
    // `GROWN_FOOT`: two stages with one stem would grow into each other
    // for ever, and a grown tree read as young would be rebuilt under a
    // player cutting its limbs.
    use crate::worldgen::{stem_of, GROWN_FOOT, TREE_STAGES};
    let mut seen = Vec::new();
    for variant in [0u32, 1, 8, 9, 0x40, 0x123_4567] {
        for stage in 0..TREE_STAGES {
            let cells = tree_cells(stage, variant, flat).expect("a stage the tree grows through");
            let stem = stem_of(&cells);
            assert_eq!(stem.1 >= GROWN_FOOT, stage == TREE_STAGES - 1, "stage {stage} stands on a foot of {}", stem.1);
            assert!(!seen.contains(&(variant, stem)), "two stages share the stem {stem:?}");
            seen.push((variant, stem));
        }
    }
    assert!(tree_cells(GIANT + 1, 0, flat).is_none());
}

#[test]
fn every_clump_of_a_tree_stands_on_its_wood_and_the_wood_under_it_runs_up_into_it() {
    // "A clump floating half a cell over a limb": a clump stands on a
    // piece (`types::can_grow_on`), and the piece under it has nothing
    // beside it, so the mesher and the collider run its post up into the
    // clump (`branch::joins`) -- asked of the joins themselves.
    for variant in [0u32, 1, 8, 9, 16, 17, 0x40, 0x61, 0x123_4567] {
        for stage in [0, 1, 2, 3, GIANT] {
            let cells = tree_cells(stage, variant, flat).unwrap();
            let world = map_of(&cells);
            // The sand the tree stands in, under the root's level.
            let ground = |y: i32| if y <= 0 { crate::types::BLOCK_SAND } else { crate::types::BLOCK_AIR };
            let at = |x: i32, y: i32, z: i32| *world.get(&(x, y, z)).unwrap_or(&ground(y));
            let mut clumps = 0;
            for (&(x, y, z), &id) in &world {
                if crate::types::block_kind(id) != crate::types::BLOCK_CACTUS {
                    continue;
                }
                clumps += 1;
                let under = at(x, y - 1, z);
                assert!(crate::types::can_grow_on(id, under), "stage {stage}: a clump at {:?} on {under:#x}", (x, y, z));
                if crate::types::is_branch(under) {
                    let (joins, _) = crate::branch::joins(|dx, dy, dz| at(x + dx, y - 1 + dy, z + dz));
                    assert_eq!(joins[0], Some(0), "stage {stage}: the wood under the clump at {:?} stops short of it", (x, y, z));
                }
            }
            assert!(clumps >= 1, "stage {stage} has no crown");
        }
    }
}

/// Some cells, for the crowns' own rolls.
const CROWN_CELLS: [(i32, i32, i32); 6] = [(0, 70, 0), (13, 64, -7), (-200, 71, 55), (584, 72, 1610), (7, 3, 1), (1000, 90, -1000)];

#[test]
fn no_box_of_a_crown_passes_through_another() {
    // **The mechanism the crown keeps from shimmering by**: thirty pads
    // in five planes laid by rule cross each other, and two boxes through
    // each other share the level faces of their rows. Every box is laid
    // where nothing already is (`crown_pieces`), so no two overlap --
    // touching, which is how a pad grows on another, is all they do.
    for s in Stage::ALL {
        for size in 0..=4 {
            for cell in CROWN_CELLS {
                let ps = crown_pieces(at_stage(s), cell, size);
                for (i, a) in ps.iter().enumerate() {
                    for b in &ps[i + 1..] {
                        let through = (0..3).all(|k| a.from[k].max(b.from[k]) < a.to[k].min(b.to[k]));
                        assert!(!through, "{s:?} size {size} at {cell:?}: {a:?} passes through {b:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_grown_crown_is_a_dense_mass_over_two_cells_across_on_limbs_that_leave_at_an_angle() {
    // "From eight blocks the crown should read as a rounded mass of pale
    // paddles wider than the trunk": the grown tree's crown is many pads,
    // spread wider than a cell either side of its trunk, on woody limbs
    // that go out as they go up -- not straight up, not straight out.
    for cell in CROWN_CELLS {
        let ps = crown_pieces(at_stage(Stage::Grown), cell, 3);
        let pads = ps.iter().filter(|p| p.matter == Matter::Pad).count();
        let bark = ps.iter().filter(|p| p.matter == Matter::Bark).count();
        let (lo, hi) = ps.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.from[0].min(p.from[2])), hi.max(p.to[0].max(p.to[2]))));
        assert!(pads >= 60, "a grown crown at {cell:?} of {pads} rows of pad");
        assert!(bark > 0, "a grown crown at {cell:?} with no woody limb");
        assert!(hi - lo >= 34.0, "a grown crown at {cell:?} {} texels across", hi - lo);
        // The woody limbs together go out at least half as far as they go
        // up: leaning, not a column of bark over the trunk.
        let span = |k: usize| {
            let woody = ps.iter().filter(|p| p.matter == Matter::Bark);
            woody.clone().map(|p| p.to[k]).fold(f32::MIN, f32::max) - woody.map(|p| p.from[k]).fold(f32::MAX, f32::min)
        };
        assert!(span(0).max(span(2)) * 2.0 >= span(1), "the limbs at {cell:?} stand straight up");
    }
    let giant = crown_pieces(at_stage(Stage::Grown), (3, 4, 5), 4).len();
    let tree = crown_pieces(at_stage(Stage::Grown), (3, 4, 5), 3).len();
    assert!(giant > tree, "a giant's crown is no bigger than a tree's");
}

#[test]
fn a_crown_in_fruit_carries_its_fruit_in_rows_on_its_rims() {
    for cell in CROWN_CELLS {
        for size in 1..=4 {
            let fruit = crown_pieces(at_stage(Stage::Fruiting), cell, size).iter().filter(|p| p.matter == Matter::Fruit).count();
            assert_eq!(fruit, usize::from(FRUIT_ON_A_CLUMP), "a crown of size {size} at {cell:?} draws {fruit} fruit");
        }
    }
}

#[test]
fn a_crowns_size_is_read_off_the_trunk_it_stands_on_and_grows_with_the_tree() {
    let tops: Vec<Option<u8>> = [0, 1, 2, 3, GIANT]
        .iter()
        .map(|&stage| {
            let cells = tree_cells(stage, 1, flat).unwrap();
            let top = cells.iter().filter(|(_, id)| crate::types::is_branch(*id)).max_by_key(|((_, y, _), _)| *y).unwrap().1;
            crown_size(top)
        })
        .collect();
    assert_eq!(tops, [Some(0), Some(1), Some(2), Some(3), Some(4)]);
    assert_eq!(crown_size(crate::types::piece_in(crate::types::BLOCK_LOG, 12)), None, "an oak's limb carries a prickly pear's crown");
}

#[test]
fn the_tree_is_the_shape_the_young_trees_machine_asks_for() {
    for stage in 0..crate::worldgen::TREE_STAGES {
        assert_eq!(
            crate::worldgen::tree_stage_cells(stage, 77, BLOCK_CACTUS, flat),
            tree_cells(stage, 77, flat),
            "the server would grow stage {stage} into another shape"
        );
    }
    // ...and the giant is the generator's alone: nothing grows into it.
    assert!(crate::worldgen::tree_stage_cells(GIANT, 77, BLOCK_CACTUS, flat).is_none());
}

#[test]
fn the_fruit_on_a_rim_stand_a_texel_apart() {
    // Side by side with no gap, two tunas read as one red slab four
    // texels wide from the front ("flat squares").
    for cell in every_cell() {
        let fruit: Vec<Piece> = pieces(at_stage(Stage::Fruiting), cell, true, false)
            .into_iter()
            .filter(|p| p.matter == Matter::Fruit)
            .collect();
        for (i, a) in fruit.iter().enumerate() {
            for b in &fruit[i + 1..] {
                let apart = |k: usize| a.to[k] < b.from[k] || b.to[k] < a.from[k];
                assert!(apart(0) || apart(1) || apart(2), "{a:?} and {b:?} touch");
            }
        }
    }
}
