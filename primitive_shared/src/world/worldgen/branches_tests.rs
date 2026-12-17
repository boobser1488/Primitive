use super::*;
use crate::types::{branch_width, has_full_top, ChunkPos, BLOCK_BIRCH_LEAVES, BLOCK_BOUGH, BLOCK_LEAVES, BLOCK_LOG, BLOCK_TWIG};
use std::collections::{HashMap, VecDeque};

/// Flat ground all round the root.
fn level_ground(_dx: i32, _dz: i32) -> i32 {
    0
}

#[test]
fn a_fork_feeds_two_leaf_tips_without_thickening_either_tip() {
    let mut tree = Grower::default();
    tree.grow((0,1,0), None, 12);
    tree.grow((0,2,0), Some((0,1,0)), 4);
    tree.grow((1,2,0), Some((0,2,0)), 4);
    tree.grow((-1,2,0), Some((0,2,0)), 4);
    tree.carry_the_crown();
    let widths: Vec<_> = tree.wood.iter().map(|&(_, id)| branch_width(id).unwrap()).collect();
    assert_eq!(widths, [12,6,4,4]);
}

/// No other tree rooted anywhere near.
fn no_neighbours(_dx: i32, _dz: i32) -> bool {
    false
}

/// Every piece reachable from the foot through faces, each no wider than
/// the one it was reached from -- the taper, asked of any tree's cells.
/// The message names the first piece that breaks it.
fn tapers_from_the_foot(cells: &[Cell]) -> Result<(), String> {
    let wood = wood_of(cells);
    let root = (0, 1, 0);
    if !wood.contains_key(&root) {
        return Err("no wood at the foot".into());
    }
    let mut seen = HashSet::from([root]);
    let mut queue = VecDeque::from([root]);
    while let Some(cell) = queue.pop_front() {
        let width = branch_width(wood[&cell]).unwrap();
        for near in faces(cell) {
            if wood.contains_key(&near) && seen.insert(near) {
                let child = branch_width(wood[&near]).unwrap();
                if child > width {
                    return Err(format!("{child} wide at {near:?} out of {width} at {cell:?}"));
                }
                queue.push_back(near);
            }
        }
    }
    match wood.keys().find(|at| !seen.contains(at)) {
        Some(at) => Err(format!("the piece at {at:?} hangs from nothing")),
        None => Ok(()),
    }
}

#[test]
fn a_young_tree_is_taller_and_thicker_at_every_stage_and_grown_at_the_last() {
    // What the server relies on to tell the stages apart and to know
    // when to stop: every stage stands higher than the one before on a
    // foot at least as wide, only the last is on `GROWN_FOOT`, and each
    // is a proper tree -- tapering, a tree and not a lattice, inside the
    // reach a grown one has. In an oak's leaves and a birch's.
    for (leaves, variant) in [BLOCK_LEAVES, BLOCK_BIRCH_LEAVES]
        .into_iter()
        .flat_map(|leaves| (0..65536u32).step_by(211).map(move |variant| (leaves, variant)))
    {
        let mut before = (0, 0u8);
        for stage in 0..TREE_STAGES {
            let cells = tree_stage_cells(stage, variant, leaves, level_ground).expect("a stage");
            let wood = wood_of(&cells);
            let top = wood.keys().map(|&(_, y, _)| y).max().unwrap_or(0);
            let (_, foot) = stem_of(&cells);
            assert!(
                top > before.0 && foot >= before.1,
                "stage {stage} of {variant:#x} is {top} tall on {foot} after {before:?}"
            );
            assert_eq!(
                foot >= GROWN_FOOT,
                stage + 1 == TREE_STAGES,
                "stage {stage} of {variant:#x} stands on a foot of {foot}"
            );
            if let Err(why) = tapers_from_the_foot(&cells) {
                panic!("stage {stage} of {variant:#x}: {why}");
            }
            for &((x, _, z), _) in &cells {
                assert!(x.abs() <= BRANCH_REACH && z.abs() <= BRANCH_REACH);
            }
            before = (top, foot);
        }
        assert!(tree_stage_cells(TREE_STAGES, variant, leaves, level_ground).is_none());
    }
}

/// Every (height, variant) a birch of pieces is built with.
fn every_birch() -> impl Iterator<Item = (i32, u32)> {
    (6..=10).flat_map(|height| (0..8192u32).step_by(29).map(move |variant| (height, variant)))
}

#[test]
fn a_birch_is_a_slender_tree_of_pieces_inside_its_reach_that_tapers_and_never_closes_a_loop() {
    // The oak's three promises -- a taper from the foot, a tree and not a
    // lattice, inside the border the tree pass walks -- asked of the
    // birch's own shape, and the birch's own two: nothing wider than a
    // birch's bark comes in, and it has limbs.
    let mut furthest = 0;
    for (height, variant) in every_birch() {
        let cells = in_bark(
            birch_tree_cells(height, variant, BLOCK_BIRCH_LEAVES, level_ground, no_neighbours),
            BLOCK_BIRCH_LOG,
        );
        if let Err(why) = tapers_from_the_foot(&cells) {
            panic!("birch {height}/{variant:#x}: {why}");
        }
        let wood = wood_of(&cells);
        let joins: usize =
            wood.keys().map(|&at| faces(at).iter().filter(|near| wood.contains_key(near)).count()).sum::<usize>() / 2;
        assert_eq!(joins, wood.len() - 1, "birch {height}/{variant:#x} closes a loop of bark");
        assert!(
            wood.values().all(|&id| crate::types::is_birch_wood(id)),
            "birch {height}/{variant:#x} has a piece in oak bark"
        );
        assert_eq!(branch_width(wood[&(0, 1, 0)]), Some(GROWN_FOOT), "a grown birch not on a grown foot");
        let limbs = wood.keys().filter(|&&(x, _, z)| (x, z) != (0, 0)).count();
        assert!(limbs >= 6, "birch {height}/{variant:#x} has {limbs} pieces of limb");
        for &((x, _, z), _) in &cells {
            assert!(x.abs() <= BIRCH_REACH && z.abs() <= BIRCH_REACH, "birch {height}/{variant:#x} reaches ({x},{z})");
            furthest = furthest.max(x.abs()).max(z.abs());
        }
    }
    assert_eq!(furthest, BIRCH_REACH, "no birch reaches its border -- are the leaves hanging off the limbs?");
}

#[test]
fn a_birch_wood_grows_birches_of_birch_pieces_and_birch_saplings() {
    // "у березы нету веток", asked of the world: a birch wood's trees are
    // pieces in birch bark rather than log cubes, and what grows between
    // them is birch.
    use crate::types::{is_birch_wood, BLOCK_BIRCH_LOG};
    let generator = WorldGen::new(2024);
    let (mut birch_pieces, mut logs, mut saplings) = (0, 0, 0);
    for chunk in crate::worldgen::tests::chunks_in(&generator, Biome::BirchForest, 12) {
        for (i, &b) in chunk.blocks.iter().enumerate() {
            if block_kind(b) == BLOCK_BIRCH_LOG {
                logs += 1;
            } else if is_birch_wood(b) {
                birch_pieces += 1;
                // A birch twig standing on the ground is a sapling's foot:
                // a limb only ever grows over air.
                let under = chunk.blocks.get(i.wrapping_sub(CHUNK_SIZE_X * CHUNK_SIZE_Z)).copied().unwrap_or(BLOCK_AIR);
                if block_kind(b) == BLOCK_TWIG && matches!(block_kind(under), BLOCK_GRASS | BLOCK_DIRT) {
                    saplings += 1;
                }
            }
        }
    }
    assert!(birch_pieces > logs, "the birch wood stands on {logs} logs against {birch_pieces} pieces");
    assert!(saplings > 0, "twelve chunks of birch wood with no birch sapling in them");
}

#[test]
fn two_trees_whose_limbs_point_at_each_other_do_not_meet_in_a_bar_of_bark() {
    // The ladders: a close wood had trees five columns apart with limbs
    // pointing at each other, and the mesher joined the tips across the
    // gap. With a root five columns east, every piece of this tree has
    // to stay more than `NEIGHBOUR_REACH` from it -- the room that
    // tree's own limbs, `LIMB_OUT` columns long, need to end a column
    // short of this one's.
    let east = |dx: i32, dz: i32| (dx, dz) == (5, 0);
    for (height, canopy, variant) in every_branch_tree() {
        let wood = wood_of(&branch_tree_cells(height, canopy, variant, BLOCK_LEAVES, level_ground, east));
        for &(x, y, z) in wood.keys() {
            assert!(
                (x - 5).abs().max(z.abs()) > NEIGHBOUR_REACH,
                "tree {height}/{canopy}/{variant:#x} grows a piece at ({x},{y},{z}), \
                 in reach of the tree rooted at (5,0)"
            );
        }
    }
}

#[test]
fn a_branch_tree_is_taller_than_the_trunk_the_biome_asked_for_and_its_limbs_are_up_the_stem() {
    // The player's ask, as numbers: the wood stands `BRANCH_TALLER` over
    // the biome's trunk, and no limb leaves the trunk lower than two
    // fifths of the way up -- a clear stem under the crown.
    for (height, canopy, variant) in every_branch_tree() {
        let wood = wood_of(&branch_tree_cells(height, canopy, variant, BLOCK_LEAVES, level_ground, no_neighbours));
        let total = height + BRANCH_TALLER;
        let top = wood.keys().map(|&(_, y, _)| y).max().unwrap_or(0);
        assert!(top > total, "tree {height}/{canopy}/{variant:#x} tops out at {top}");
        let lowest_limb = wood.keys().filter(|&&(x, _, z)| (x, z) != (0, 0)).map(|&(_, y, _)| y).min();
        if let Some(y) = lowest_limb {
            assert!(
                y * 5 >= total * 2,
                "tree {height}/{canopy}/{variant:#x} has a limb at {y} of a {total}-block trunk"
            );
        }
    }
}

#[test]
fn a_branch_acacia_is_a_crooked_stem_of_pieces_under_a_plate_inside_its_reach() {
    let mut crooked = 0;
    let mut forked = 0;
    for variant in (0..65536u32).step_by(97) {
        for trunk in 2..=6 {
            for canopy in 1..=4 {
                let cells = acacia_branch_cells(trunk, canopy, variant, level_ground);
                for &((x, y, z), _) in &cells {
                    assert!(
                        x.abs() <= super::super::ACACIA_REACH && z.abs() <= super::super::ACACIA_REACH,
                        "acacia {trunk}/{canopy}/{variant:#x} reaches ({x},{z})"
                    );
                    assert!(y >= 1, "acacia {variant:#x} has a cell under its own root");
                }
                if let Err(why) = tapers_from_the_foot(&cells) {
                    panic!("acacia {trunk}/{canopy}/{variant:#x}: {why}");
                }
                assert!(
                    cells.iter().any(|&(_, id)| id == BLOCK_ACACIA_LEAVES),
                    "acacia {variant:#x} has no plate"
                );
                let wood = wood_of(&cells);
                crooked += usize::from(wood.keys().any(|&(x, _, z)| x != 0 && z != 0));
                forked += usize::from(wood.keys().any(|&(x, _, _)| x.abs() == 2));
            }
        }
    }
    assert!(crooked > 0, "no branch acacia leans");
    assert!(forked > 0, "no branch acacia forks");
}

#[test]
fn a_branch_baobab_is_a_bole_of_the_widest_pieces_with_limbs_inside_the_old_tree_border() {
    for variant in (0..65536u32).step_by(61) {
        let cells = baobab_branch_cells(variant, level_ground);
        let height = baobab_height(variant);
        for &((x, _, z), _) in &cells {
            assert!(
                x.abs() <= super::super::OLD_TREE_REACH && z.abs() <= super::super::OLD_TREE_REACH,
                "baobab {variant:#x} reaches ({x},{z})"
            );
        }
        if let Err(why) = tapers_from_the_foot(&cells) {
            panic!("baobab {variant:#x}: {why}");
        }
        let wood = wood_of(&cells);
        assert_eq!(branch_width(wood[&(0, 1, 0)]), Some(16), "baobab {variant:#x} is thin at the foot");
        let limbs = wood.keys().filter(|&&(_, y, _)| y > height).count();
        assert!(limbs >= 3 * 3, "baobab {variant:#x} has {limbs} pieces of limb over its bole");
    }
}

#[test]
fn a_savanna_grows_its_acacias_out_of_pieces() {
    // Twelve chunks, not one: open savanna holds a tree in two thousand
    // columns between its groves (`SAVANNA_OPEN_SPACING`), and the first
    // version of this test asked a single chunk that had none.
    //
    // It used to compare the ordinary world against the branch world; the
    // two are one world now, so it asks the one world that its acacias are
    // wood of pieces and not columns of logs. A log or two may still stand
    // in a savanna -- a fallen giant, a ruin -- which is why the bar is
    // "more pieces than logs" and not "no logs".
    // A savanna world: a temperate one has no savanna near enough to
    // search since the Earth's scale (`worldgen::tests::world_for`).
    let world = crate::worldgen::tests::world_for(1337, Biome::Savanna);
    let pieces = |chunk: &Chunk| chunk.blocks.iter().filter(|&&b| is_branch(b)).count();
    let logs = |chunk: &Chunk| chunk.blocks.iter().filter(|&&b| b == BLOCK_LOG).count();
    let (mut all_pieces, mut all_logs) = (0, 0);
    for chunk in crate::worldgen::tests::chunks_in(&world, Biome::Savanna, 12) {
        all_pieces += pieces(&chunk);
        all_logs += logs(&chunk);
    }
    assert!(all_pieces > 0, "twelve chunks of savanna grew no branches");
    assert!(all_pieces > all_logs, "the savanna stands on {all_logs} logs against {all_pieces} pieces");
}

#[test]
fn a_limb_never_grows_into_or_onto_the_ground_beside_its_tree() {
    // The bug the first pictures showed: a wood on rolling ground had
    // limbs lying on the rise beside their tree, and limbs written into
    // the hillside. Asked against a slope climbing to the north-east,
    // steep enough to reach every limb level: every piece off the trunk
    // has at least one cell of air between it and the ground under it.
    let slope = |dx: i32, dz: i32| 2 * (dx + dz);
    for (height, canopy, variant) in every_branch_tree() {
        for ((dx, dy, dz), id) in branch_tree_cells(height, canopy, variant, BLOCK_LEAVES, slope, no_neighbours) {
            if is_branch(id) && (dx, dz) != (0, 0) {
                assert!(
                    dy >= slope(dx, dz) + 2,
                    "tree {height}/{canopy}/{variant:#x} grows a piece at ({dx},{dy},{dz}) \
                     over ground at {}",
                    slope(dx, dz)
                );
            }
        }
    }
    for variant in 0..4096 {
        for ((dx, dy, dz), id) in sapling_cells(variant, BLOCK_LEAVES, slope) {
            if is_branch(id) && (dx, dz) != (0, 0) {
                assert!(dy >= slope(dx, dz) + 2, "sapling {variant:#x} has a shoot in the ground");
            }
        }
    }
}

/// The wood of a tree as the chunk will hold it: later writes win.
fn wood_of(cells: &[Cell]) -> HashMap<(i32, i32, i32), BlockId> {
    cells.iter().filter(|(_, id)| is_branch(*id)).copied().collect()
}

fn faces((x, y, z): (i32, i32, i32)) -> [(i32, i32, i32); 6] {
    [
        (x + 1, y, z),
        (x - 1, y, z),
        (x, y + 1, z),
        (x, y - 1, z),
        (x, y, z + 1),
        (x, y, z - 1),
    ]
}

/// Every (height, canopy, variant) a branching tree is built with, and
/// a spread of variants past them.
fn every_branch_tree() -> impl Iterator<Item = (i32, i32, u32)> {
    (4..=9).flat_map(|height| {
        [2, MAX_CANOPY_RADIUS]
            .into_iter()
            .flat_map(move |canopy| (0..8192u32).step_by(37).map(move |variant| (height, canopy, variant)))
    })
}

#[test]
fn every_piece_of_a_branch_tree_hangs_from_the_trunk_and_is_no_thicker_than_what_holds_it() {
    // The taper is the whole of what this tree is: a limb thicker than
    // the trunk it grows out of, or a twig holding up a bough, is a
    // tree drawn upside down. Asked by walking out from the foot, so a
    // piece that hangs from nothing is caught as well.
    for (height, canopy, variant) in every_branch_tree() {
        let wood = wood_of(&branch_tree_cells(height, canopy, variant, BLOCK_LEAVES, level_ground, no_neighbours));
        let root = (0, 1, 0);
        assert_eq!(
            wood.get(&root).map(|&id| block_kind(id)),
            Some(BLOCK_BOUGH),
            "tree {height}/{canopy}/{variant:#x} has no bough at its foot"
        );
        let mut seen: HashMap<(i32, i32, i32), u32> = HashMap::from([(root, 0)]);
        let mut queue = VecDeque::from([root]);
        while let Some(cell) = queue.pop_front() {
            let width = branch_width(wood[&cell]).unwrap();
            for near in faces(cell) {
                if wood.contains_key(&near) && !seen.contains_key(&near) {
                    let child = branch_width(wood[&near]).unwrap();
                    assert!(
                        child <= width,
                        "tree {height}/{canopy}/{variant:#x}: a piece {child} wide at {near:?} \
                         grows out of one {width} wide at {cell:?}"
                    );
                    seen.insert(near, seen[&cell] + 1);
                    queue.push_back(near);
                }
            }
        }
        for at in wood.keys() {
            assert!(
                seen.contains_key(at),
                "tree {height}/{canopy}/{variant:#x}: the piece at {at:?} hangs from nothing"
            );
        }
    }
}

#[test]
fn a_branch_tree_is_a_tree_and_not_a_lattice() {
    // The mesher joins every piece to every piece beside it. A tree
    // whose pieces touch in a loop is drawn with a closed square of
    // bark in its crown -- a limb's tip turned up beside the trunk and
    // joined straight back to it. A tree of n pieces has n - 1 joins.
    let joins = |wood: &HashMap<(i32, i32, i32), BlockId>| {
        wood.keys()
            .map(|&at| faces(at).iter().filter(|near| wood.contains_key(near)).count())
            .sum::<usize>()
            / 2
    };
    for (height, canopy, variant) in every_branch_tree() {
        let wood = wood_of(&branch_tree_cells(height, canopy, variant, BLOCK_LEAVES, level_ground, no_neighbours));
        assert_eq!(
            joins(&wood),
            wood.len() - 1,
            "tree {height}/{canopy}/{variant:#x} closes a loop of bark"
        );
    }
    for variant in 0..4096 {
        let wood = wood_of(&sapling_cells(variant, BLOCK_LEAVES, level_ground));
        assert_eq!(joins(&wood), wood.len() - 1, "sapling {variant:#x} closes a loop");
    }
}

#[test]
fn a_branch_tree_stays_inside_the_border_the_tree_pass_walks() {
    // `place_trees` roots a broadleaf up to `MAX_CANOPY_RADIUS` outside
    // the chunk and no further. A leaf past that is a leaf missing from
    // one side of a tree on every chunk seam.
    let mut furthest = 0;
    for (height, canopy, variant) in every_branch_tree() {
        for ((x, y, z), _) in
            branch_tree_cells(height, canopy, variant, BLOCK_LEAVES, level_ground, no_neighbours)
        {
            assert!(
                x.abs() <= BRANCH_REACH && z.abs() <= BRANCH_REACH,
                "tree {height}/{canopy}/{variant:#x} reaches ({x},{z})"
            );
            assert!(
                y >= 1 && y <= height + BRANCH_TALLER + 3,
                "tree {height} puts a cell at height {y}"
            );
            furthest = furthest.max(x.abs()).max(z.abs());
        }
    }
    assert_eq!(furthest, BRANCH_REACH, "no branch tree reaches its border -- is the crown there?");
}

#[test]
fn a_sapling_is_a_few_twigs_a_hand_can_take_and_a_tuft_of_leaves() {
    let mut heights = HashSet::new();
    for variant in 0..4096 {
        let cells = sapling_cells(variant, BLOCK_LEAVES, level_ground);
        let wood = wood_of(&cells);
        for (&(x, _, z), &id) in &wood {
            assert_eq!(block_kind(id), BLOCK_TWIG, "sapling {variant:#x} has wood an axe is needed for");
            assert!(x.abs() <= SAPLING_REACH && z.abs() <= SAPLING_REACH);
        }
        let stem = (1..).take_while(|&y| wood.contains_key(&(0, y, 0))).count();
        assert!((2..=4).contains(&stem), "sapling {variant:#x} is {stem} twigs tall");
        heights.insert(stem);
        assert!(
            cells.iter().any(|&(_, id)| id == BLOCK_LEAVES),
            "sapling {variant:#x} has no leaves"
        );
        for ((x, _, z), _) in &cells {
            assert!(x.abs() <= SAPLING_REACH && z.abs() <= SAPLING_REACH);
        }
    }
    assert_eq!(heights.len(), 3, "saplings come in {heights:?} heights, not two, three and four");
}

/// The first forest the transect finds, and the generator that made it.
fn a_forest_in_both_worlds() -> (Chunk, WorldGen) {
    let ordinary = WorldGen::new(2024);
    let forest = crate::worldgen::tests::chunk_in(&ordinary, Biome::Forest)
        .expect("no forest anywhere on the transect for seed 2024");
    (forest, WorldGen::new(2024))
}

#[test]
fn a_forest_grows_its_broadleaf_out_of_pieces() {
    // This compared an ordinary forest of logs with a branch world's
    // forest of pieces, and promised the ordinary one was untouched. The
    // branch world is the ordinary world now (`Preset::Normal`), so the one
    // forest is asked what the branch world was: its trees are wood of
    // pieces, and the same chunk made twice is the same chunk.
    let (forest, generator) = a_forest_in_both_worlds();
    let pieces = forest.blocks.iter().filter(|&&b| is_branch(b)).count();
    assert!(pieces > 0, "a forest grew no branches");
    assert!(
        generator.generate_chunk(forest.pos).blocks == forest.blocks,
        "the same forest came out different the second time"
    );
}

#[test]
fn saplings_grow_in_a_branch_world_and_stand_on_the_ground() {
    let generator = WorldGen::new(2024);
    let mut saplings = 0;
    for biome in [Biome::Forest, Biome::Plains] {
        for chunk in crate::worldgen::tests::chunks_in(&generator, biome, 6) {
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    for y in 1..CHUNK_SIZE_Y - 1 {
                        let here = chunk.get(x, y, z);
                        if block_kind(here) != BLOCK_TWIG || is_branch(chunk.get(x, y - 1, z)) {
                            continue;
                        }
                        // A twig with no wood under it: the foot of a
                        // sapling, or the end of a limb over the grass.
                        let under = chunk.get(x, y - 1, z);
                        if !matches!(block_kind(under), BLOCK_GRASS | BLOCK_DIRT) {
                            continue;
                        }
                        let stem = (y..CHUNK_SIZE_Y).take_while(|&up| is_branch(chunk.get(x, up, z))).count();
                        assert!(stem <= 4, "a sapling {stem} tall at ({x},{y},{z}) of {:?}", chunk.pos);
                        // ...and it is the stage the server will grow it from.
                        let (gx, gz) = (
                            chunk.pos.x * CHUNK_SIZE_X as i32 + x as i32,
                            chunk.pos.z * CHUNK_SIZE_Z as i32 + z as i32,
                        );
                        let stage =
                            tree_stage_cells(0, young_tree_variant(gx, gz), BLOCK_LEAVES, level_ground).unwrap();
                        assert_eq!(
                            stem as i32,
                            stem_of(&stage).0,
                            "the sapling at ({gx},{gz}) is not the one the server would grow"
                        );
                        saplings += 1;
                    }
                }
            }
        }
    }
    assert!(saplings > 0, "twelve chunks of forest and plain and not one sapling");
}

#[test]
fn every_piece_of_wood_in_a_branch_wood_is_joined_to_the_ground() {
    // **The seam test.** Both chunks of a border decide a tree from the
    // same hash, and if they ever disagreed the part one of them drew
    // would hang from a trunk the other did not. So the middle chunk of
    // a square of nine is walked, and every piece in it has to reach,
    // through pieces, one that stands on something solid -- wherever in
    // the nine that foot is.
    let (forest, generator) = a_forest_in_both_worlds();
    let mut chunks = HashMap::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let pos = ChunkPos::new(forest.pos.x + dx, forest.pos.z + dz);
            chunks.insert((dx, dz), generator.generate_chunk(pos));
        }
    }
    let size = CHUNK_SIZE_X as i32;
    let look = |x: i32, y: i32, z: i32| -> Option<BlockId> {
        if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
            return None;
        }
        let chunk = chunks.get(&(x.div_euclid(size), z.div_euclid(size)))?;
        Some(chunk.get(x.rem_euclid(size) as usize, y as usize, z.rem_euclid(size) as usize))
    };
    let mut walked = 0;
    for y in 1..CHUNK_SIZE_Y as i32 {
        for z in 0..size {
            for x in 0..size {
                if !look(x, y, z).is_some_and(is_branch) {
                    continue;
                }
                walked += 1;
                let mut seen = HashSet::from([(x, y, z)]);
                let mut queue = VecDeque::from([(x, y, z)]);
                let mut grounded = false;
                while let Some((cx, cy, cz)) = queue.pop_front() {
                    let under = look(cx, cy - 1, cz);
                    if under.is_some_and(|b| !is_branch(b) && has_full_top(b)) {
                        grounded = true;
                        break;
                    }
                    for near in faces((cx, cy, cz)) {
                        if look(near.0, near.1, near.2).is_some_and(is_branch) && seen.insert(near) {
                            queue.push_back(near);
                        }
                    }
                }
                assert!(
                    grounded,
                    "the piece at ({x},{y},{z}) of {:?} hangs from nothing in the chunks round it",
                    forest.pos
                );
            }
        }
    }
    assert!(walked > 0, "no wood in the middle chunk to walk");
}
