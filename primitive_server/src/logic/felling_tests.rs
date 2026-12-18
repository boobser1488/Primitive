use super::*;
use primitive_shared::types::{block_axis, BLOCK_AIR, BLOCK_STONE};

/// **A hive is part of the tree it grew on, and a felled tree takes it.**
///
/// Nothing holds a hive up (`blocks`, `propped: false`), so felling the
/// oak under one left the comb hanging in the air over an empty stump --
/// still filling, still stinging, attached to a trunk that was on the
/// ground beside it. `take_the_hives` is what brings it down, and what
/// the plan hands back is the honey that was in it so the caller can
/// drop it and charge the bees for it.
#[test]
fn a_felled_tree_takes_the_hive_off_its_own_trunk_and_leaves_the_neighbours_alone() {
    use primitive_shared::bees::{hive_holding, honey_in, HIVE_FULL};
    use primitive_shared::types::{hive_against, Facing};

    // Two trees a few cells apart, each with a hive on the side facing
    // the other, and the near one is cut at the foot.
    let g = 20;
    let world = Wood::new(g)
        .tree(0, 0, 6)
        .tree(4, 0, 6)
        // On the east wall of the near trunk: the comb is in the cell at
        // +x, and its side points back west at the bark.
        .put((1, g + 5, 0), hive_against(hive_holding(HIVE_FULL), Facing::West))
        // ...and on the west wall of the far one, in the cell at 3.
        .put((3, g + 5, 0), hive_against(hive_holding(1), Facing::East))
        .put((0, g + 1, 0), BLOCK_AIR);
    let plan = fell((0, g + 1, 0), world.look(), None);

    assert!(
        plan.cleared.contains(&(1, g + 5, 0)),
        "the hive on the felled trunk was left hanging in the air: {:?}",
        plan.hives
    );
    assert_eq!(plan.hives.len(), 1, "a fall took a hive that was not on its trunk: {:?}", plan.hives);
    assert_eq!(plan.hives[0].0, (1, g + 5, 0));
    assert_eq!(honey_in(plan.hives[0].1), HIVE_FULL, "the fall forgot what was in the comb");
    assert!(
        !plan.cleared.contains(&(3, g + 5, 0)),
        "felling one tree robbed the hive on the tree beside it"
    );
}

/// **The twigs growing out of a felled trunk come down with it.** A fir grows
/// stubs below its crown, and felling one left two twigs hanging in the air
/// over the stump. A twig on the tree beside it stays.
#[test]
fn a_felled_trunk_takes_the_twigs_off_its_sides_and_leaves_the_neighbours() {
    use primitive_shared::types::BLOCK_TWIG;
    let g = 20;
    let world = Wood::new(g)
        .tree(0, 0, 6)
        .tree(4, 0, 6)
        .put((1, g + 3, 0), BLOCK_TWIG)
        .put((0, g + 4, -1), BLOCK_TWIG)
        .put((3, g + 3, 0), BLOCK_TWIG)
        .put((0, g + 1, 0), BLOCK_AIR);
    let plan = fell((0, g + 1, 0), world.look(), None);
    assert!(plan.cleared.contains(&(1, g + 3, 0)), "a twig was left hanging off the felled trunk");
    assert!(plan.cleared.contains(&(0, g + 4, -1)), "a twig was left hanging off the felled trunk");
    assert!(!plan.cleared.contains(&(3, g + 3, 0)), "felling one tree took a twig off the tree beside it");
}

/// A tree with nothing on it still reports no hives, and the comb's cell
/// is never counted as crown: the lane is chosen before the hives are
/// taken, so a hive cannot tip a tree over (see `fell`).
#[test]
fn a_hive_on_a_trunk_does_not_change_which_way_the_tree_goes() {
    use primitive_shared::bees::{hive_holding, HIVE_FULL};
    use primitive_shared::types::{hive_against, Facing};

    let g = 20;
    let bare = Wood::new(g).tree(0, 0, 6).put((0, g + 1, 0), BLOCK_AIR);
    let plain = fell((0, g + 1, 0), bare.look(), None);
    assert!(plain.hives.is_empty(), "a tree with no hive on it reported one");

    let hived = Wood::new(g)
        .tree(0, 0, 6)
        .put((1, g + 5, 0), hive_against(hive_holding(HIVE_FULL), Facing::West))
        .put((0, g + 1, 0), BLOCK_AIR);
    let with = fell((0, g + 1, 0), hived.look(), None);
    assert_eq!(
        direction_of(&with, (0, 0)),
        direction_of(&plain, (0, 0)),
        "the comb on the trunk changed the way the tree fell"
    );
    assert_eq!(with.laid, plain.laid, "the comb on the trunk moved the logs");
}

#[test]
fn a_dead_tree_with_no_crown_falls_and_lays_every_log_it_was() {
    // A bare trunk exactly as `Biome::DeadForest` plants one: no leaf
    // anywhere over it. It used to be left standing on air over the cut
    // ("в мёртвом лесу деревья вообще не падают"), and before that it
    // fell and kept a third of itself ("пропадают"). Both halves: it
    // comes down, and nothing of it goes missing.
    let mut world = Wood::new(20);
    for n in 1..=7 {
        world = world.put((0, 20 + n, 0), BLOCK_LOG);
    }
    world = world.put((0, 21, 0), BLOCK_AIR); // the log a player just cut
    let plan = cut(&world, 0, 0);
    for n in 2..=7 {
        assert!(plan.cleared.contains(&(0, 20 + n, 0)), "the dead trunk's log at y={} was left in the air", 20 + n);
    }
    assert_eq!(plan.leaves, 0, "a bare trunk brought down leaves it never had");
    assert_eq!(plan.laid.len() as u32 + plan.spare, 6, "six logs stood over the cut and the fall gave back another number");
    assert!(plan.laid.iter().all(|&((_, y, _), b)| y == 21 && block_axis(b) != Axis::Y), "the dead trunk did not lie down");
}

/// The same claim against the real generator: a `Biome::DeadForest`
/// chunk, a real standing trunk's foot found in it, cut, and every log
/// over the cut accounted for as laid or spare.
#[test]
fn a_real_dead_forest_tree_comes_down_whole_from_its_foot() {
    use primitive_shared::types::{ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
    use primitive_shared::worldgen::{Biome, WorldGen};

    let gen = WorldGen::new(12345);
    let mut checked = 0;
    // **Wide and sparse, and stopping once there is enough**: a dead
    // wood is a rare burnt patch now (`worldgen::WorldGen::burnt`), a
    // clearing every several kilometres rather than a sixth of the land,
    // and a square of two kilometres round the origin may hold none.
    'search: for cx in (-360..360).step_by(3) {
        for cz in (-360..360).step_by(3) {
            if checked > 20 {
                break 'search;
            }
            let (gx, gz) = (cx * CHUNK_SIZE_X as i32 + 8, cz * CHUNK_SIZE_Z as i32 + 8);
            if gen.biome_at(gx, gz) != Biome::DeadForest {
                continue;
            }
            let chunk = gen.generate_chunk(ChunkPos::new(cx, cz));
            for lx in 3..CHUNK_SIZE_X - 3 {
                for lz in 3..CHUNK_SIZE_Z - 3 {
                    let col_gx = cx * CHUNK_SIZE_X as i32 + lx as i32;
                    let col_gz = cz * CHUNK_SIZE_Z as i32 + lz as i32;
                    if gen.biome_at(col_gx, col_gz) != Biome::DeadForest {
                        continue;
                    }
                    for ly in 1..(CHUNK_SIZE_Y - 2) {
                        let (here, above) = (chunk.get(lx, ly, lz), chunk.get(lx, ly + 1, lz));
                        if !is_standing_trunk(here) || !is_standing_trunk(above) || is_standing_trunk(chunk.get(lx, ly - 1, lz)) {
                            continue;
                        }
                        let stump = (lx as i32, ly as i32, lz as i32);
                        let look = |x: i32, y: i32, z: i32| {
                            if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 || y < 0 || y >= CHUNK_SIZE_Y as i32 {
                                return None;
                            }
                            if (x, y, z) == stump {
                                return Some(BLOCK_AIR); // already cut
                            }
                            Some(chunk.get(x as usize, y as usize, z as usize))
                        };
                        let over: Vec<(i32, i32, i32)> = (ly + 1..CHUNK_SIZE_Y)
                            .take_while(|&y| is_standing_trunk(chunk.get(lx, y, lz)))
                            .map(|y| (lx as i32, y as i32, lz as i32))
                            .collect();
                        let plan = fell(stump, look, None);
                        for log in &over {
                            assert!(
                                plan.cleared.contains(log),
                                "a real dead-forest trunk at {stump:?} in chunk {:?} left its log at {log:?} standing on air",
                                (cx, cz)
                            );
                        }
                        assert_eq!(
                            plan.laid.len() + plan.spare as usize,
                            over.len(),
                            "a real dead-forest trunk at {stump:?} of {} logs over the cut gave back another number",
                            over.len()
                        );
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 5, "found too few dead-forest trunks to trust the result ({checked})");
}

// ---- savanna ----

#[test]
fn a_real_acacia_comes_down_whole_and_leaves_nothing_in_the_air() {
    // The crooked stem from the generator rather than typed in: the
    // shape standing in the world today is a fact about the generator,
    // and a hand-built acacia would go on passing after the real one
    // changed. It is `branches::place_branch_acacia` now -- the ordinary
    // world grows its acacias out of pieces -- so a root is a log or a
    // piece of branch, and what has to come down is either.
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_DIRT, BLOCK_GRASS, CHUNK_SIZE_X};
    use primitive_shared::worldgen::{Biome, Preset, WorldGen, Zone};

    // **In the tropics**, where open savanna is the country: at real
    // scale a temperate world has none within a day's walk
    // (`worldgen::Zone`), and the dry belt's is broken up by desert, so
    // lone acacias there are too few to trust a count.
    let gen = WorldGen::with_zone(12345, Preset::Normal, Zone::Tropics);
    let side = CHUNK_SIZE_X as i32;
    let reach = ACACIA_REACH;
    let (mut places, mut checked) = (0, 0);
    // **Along the transect, as the generator's own tests search.**
    // Climate lies by latitude, and there is no savanna within a
    // kilometre of spawn: the first version of this looked in a
    // square round the origin, found no savanna at all, and said so
    // as "too few lone acacias (0)" -- a sentence about felling,
    // failing about a map. See `worldgen::tests::chunks_in`.
    'search: for cz in (-360..360).step_by(4) {
        for cx in (-160..160).step_by(5) {
            if places == 40 {
                break 'search;
            }
            if gen.biome_at(cx * side + 8, cz * side + 8) != Biome::Savanna {
                continue;
            }
            places += 1;
            // Three chunks by three, so a tree near the edge of the
            // middle one is all there -- and so is any neighbour close
            // enough to have leaves in its box.
            let mut near: Vec<Chunk> = Vec::new();
            for dz in -1..=1 {
                for dx in -1..=1 {
                    near.push(gen.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
                }
            }
            let at = |x: i32, y: i32, z: i32| -> Option<BlockId> {
                if !(0..3 * side).contains(&x)
                    || !(0..3 * side).contains(&z)
                    || !(0..CHUNK_SIZE_Y as i32).contains(&y)
                {
                    return None;
                }
                let chunk = &near[((z / side) * 3 + x / side) as usize];
                Some(chunk.get((x % side) as usize, y as usize, (z % side) as usize))
            };
            let soil = |x: i32, y: i32, z: i32| {
                at(x, y, z).is_some_and(|b| {
                    matches!(
                        block_kind(b),
                        BLOCK_GRASS | BLOCK_DIRT | primitive_shared::types::BLOCK_SANDY_SOIL | primitive_shared::types::BLOCK_DRY_TURF
                    )
                })
            };
            // **A trunk of pieces stands on soil, or on its own flare in
            // it.** Where the generator's slope wanted a lip under a
            // trunk it put the trunk's log in that cell instead
            // (`worldgen::lips`), so the lowest piece stands on a log and
            // the log on the ground. Asked for soil directly under the
            // wood, this missed every tree rooted in a lip -- and the
            // crowding check below then called a grove a lone acacia and
            // blamed felling for the neighbour's leaves. A log-cube trunk
            // needs no arm of its own: its flare is one more log of it,
            // and that log stands on the ground.
            let ground_under = |x: i32, y: i32, z: i32| {
                at(x, y, z).is_some_and(|b| {
                    !is_standing_trunk(b) && !primitive_shared::types::is_branch(b) && primitive_shared::types::is_collidable(b)
                })
            };
            let rooted = |x: i32, y: i32, z: i32| {
                at(x, y, z).is_some_and(|b| is_standing_trunk(b) || primitive_shared::types::is_branch(b))
                    && (soil(x, y - 1, z)
                        || (at(x, y, z).is_some_and(primitive_shared::types::is_branch)
                            && at(x, y - 1, z).is_some_and(is_standing_trunk)
                            && ground_under(x, y - 2, z)))
            };
            // Roots anywhere their whole neighbourhood is inside the
            // three chunks, not only in the middle one: at the
            // savanna's spacing a lone acacia is about one tree in
            // six, and the middle chunk holds about one tree.
            for lz in 2 * reach..3 * side - 2 * reach {
                for lx in 2 * reach..3 * side - 2 * reach {
                    let Some(ly) = (1..CHUNK_SIZE_Y as i32).find(|&ly| rooted(lx, ly, lz))
                    else {
                        continue;
                    };
                    let world = ((cx - 1) * side + lx, (cz - 1) * side + lz);
                    if gen.biome_at(world.0, world.1) != Biome::Savanna {
                        continue;
                    }
                    // **Alone**: no other root within two reaches, so
                    // every leaf in this tree's box is this tree's.
                    //
                    // **At any height whose crown could reach the box,
                    // not four blocks either way.** On a hillside a
                    // neighbour rooted five up the slope hangs its
                    // plate straight into this tree's box and passed
                    // for "alone"; felling rightly left its leaves,
                    // and the test called that a leaf left in the air.
                    // It surfaced when the savanna grew into warmer,
                    // hillier country and its trees gathered into
                    // groves -- a fact about the sample, not about
                    // felling.
                    let crowded = (-2 * reach..=2 * reach).any(|dz| {
                        (-2 * reach..=2 * reach).any(|dx| {
                            (dx, dz) != (0, 0)
                                && (ly - MAX_TRUNK..=ly + MAX_TRUNK)
                                    .any(|y| rooted(lx + dx, y, lz + dz))
                        })
                    });
                    if crowded {
                        continue;
                    }
                    let stump = (lx, ly, lz);
                    let look = |x: i32, y: i32, z: i32| {
                        if (x, y, z) == stump {
                            Some(BLOCK_AIR) // already cut
                        } else {
                            at(x, y, z)
                        }
                    };
                    let plan = fell(stump, look, None);
                    for dy in 1..=MAX_TRUNK {
                        for dz in -reach..=reach {
                            for dx in -reach..=reach {
                                let cell = (lx + dx, ly + dy, lz + dz);
                                let Some(block) = at(cell.0, cell.1, cell.2) else {
                                    continue;
                                };
                                if is_standing_trunk(block)
                                    || primitive_shared::types::is_branch(block)
                                    || block_kind(block) == BLOCK_ACACIA_LEAVES
                                {
                                    assert!(
                                        plan.cleared.contains(&cell),
                                        "felling the acacia rooted at {world:?} left \
                                         block {} standing at {cell:?}",
                                        block_kind(block)
                                    );
                                }
                            }
                        }
                    }
                    checked += 1;
                }
            }
        }
    }
    assert!(places > 0, "no savanna anywhere along the transect for seed 12345");
    assert!(checked >= 3, "found too few lone acacias to trust the result ({checked})");
}

#[test]
fn a_crooked_trunk_is_followed_only_where_an_acacia_crown_says_it_is_a_tree() {
    // A gable end a player stacked out of logs: a column, then two
    // steps up across corners. That is the exact shape of an acacia's
    // limb, and felling one column of a house by its bottom log must
    // not take the steps above it.
    let mut gable = Wood::new(20);
    for y in 21..=23 {
        gable = gable.put((0, y, 0), BLOCK_LOG);
    }
    gable = gable
        .put((1, 24, 0), BLOCK_LOG)
        .put((2, 25, 0), BLOCK_LOG)
        .put((0, 21, 0), BLOCK_AIR);
    let plan = cut(&gable, 0, 0);
    assert!(plan.cleared.contains(&(0, 23, 0)), "the straight column stopped coming down");
    assert!(
        !plan.cleared.contains(&(1, 24, 0)),
        "felling one column of a stepped gable took the step above it"
    );

    // ...and the same logs with an acacia's plate on the end are a
    // tree, and come down whole.
    let acacia = gable
        .put((2, 26, 0), BLOCK_ACACIA_LEAVES)
        .put((3, 26, 0), BLOCK_ACACIA_LEAVES)
        .put((5, 26, 1), BLOCK_ACACIA_LEAVES);
    let plan = cut(&acacia, 0, 0);
    for cell in [(1, 24, 0), (2, 25, 0), (2, 26, 0), (3, 26, 0), (5, 26, 1)] {
        assert!(
            plan.cleared.contains(&cell),
            "the acacia's limb or plate at {cell:?} was left in the air"
        );
    }
}

/// A world of air over stone at `ground`, with whatever is put into
/// it on top.
struct Wood {
    ground: i32,
    cells: std::collections::HashMap<(i32, i32, i32), BlockId>,
}

impl Wood {
    fn new(ground: i32) -> Self {
        Self {
            ground,
            cells: std::collections::HashMap::new(),
        }
    }

    /// A trunk of `height` standing on the ground at (x, z), with a
    /// canopy over it.
    fn tree(mut self, x: i32, z: i32, height: i32) -> Self {
        for n in 0..height {
            self.cells.insert((x, self.ground + 1 + n, z), BLOCK_LOG);
        }
        let top = self.ground + height;
        for ly in (top - 1)..=(top + 1) {
            for lz in -2..=2i32 {
                for lx in -2..=2i32 {
                    if lx == 0 && lz == 0 && ly <= top {
                        continue;
                    }
                    self.cells.entry((x + lx, ly, z + lz)).or_insert(BLOCK_LEAVES);
                }
            }
        }
        self
    }

    fn put(mut self, at: (i32, i32, i32), block: BlockId) -> Self {
        self.cells.insert(at, block);
        self
    }

    fn look(&self) -> impl Fn(i32, i32, i32) -> Option<BlockId> + '_ {
        move |x, y, z| {
            if !(0..CHUNK_SIZE_Y as i32).contains(&y) {
                return None;
            }
            if let Some(&block) = self.cells.get(&(x, y, z)) {
                return Some(block);
            }
            Some(if y <= self.ground { BLOCK_STONE } else { BLOCK_AIR })
        }
    }
}

/// Cutting the base: the cell is already air by the time `fell` runs.
fn cut(world: &Wood, x: i32, z: i32) -> Felled {
    fell((x, world.ground + 1, z), world.look(), None)
}

/// ...with somebody standing at `from`, which is the last tie-break.
fn cut_standing_at(world: &Wood, x: i32, z: i32, from: (i32, i32)) -> Felled {
    fell((x, world.ground + 1, z), world.look(), Some(from))
}

/// Which way the trunk went, as a step.
fn direction_of(plan: &Felled, stump: (i32, i32)) -> (i32, i32) {
    let ((lx, _, lz), _) = *plan
        .laid
        .iter()
        .find(|((lx, _, lz), _)| (*lx, *lz) != stump)
        .expect("a felled tree laid nothing away from its stump");
    ((lx - stump.0).signum(), (lz - stump.1).signum())
}

/// A small tree of branches as `worldgen::branches` grows one: boughs
/// twelve, ten and eight wide and a twig of six on the ground at (0, 0),
/// a limb to +X out of the third piece -- out, out and up, four, two and
/// two -- and leaves over its tip and over the top.
fn branch_tree(world: Wood) -> Wood {
    use primitive_shared::types::branch;
    let g = world.ground;
    world
        .put((0, g + 1, 0), branch(12))
        .put((0, g + 2, 0), branch(10))
        .put((0, g + 3, 0), branch(8))
        .put((0, g + 4, 0), branch(6))
        .put((1, g + 3, 0), branch(4))
        .put((2, g + 3, 0), branch(2))
        .put((2, g + 4, 0), branch(2))
        .put((2, g + 5, 0), BLOCK_LEAVES)
        .put((0, g + 5, 0), BLOCK_LEAVES)
        .put((-1, g + 5, 0), BLOCK_LEAVES)
}

#[test]
fn a_tree_of_branches_cut_at_the_foot_comes_down_as_logs_sticks_and_leaves() {
    let world = branch_tree(Wood::new(20)).put((0, 21, 0), BLOCK_AIR);
    let plan = cut(&world, 0, 0);
    for piece in [(0, 22, 0), (0, 23, 0), (0, 24, 0), (1, 23, 0), (2, 23, 0), (2, 24, 0)] {
        assert!(plan.cleared.contains(&piece), "the piece at {piece:?} was left in the air");
    }
    for leaf in [(2, 25, 0), (0, 25, 0), (-1, 25, 0)] {
        assert!(plan.cleared.contains(&leaf), "the leaf at {leaf:?} was left in the air");
    }
    // Two boughs over the cut are timber, and a fall gives back both.
    assert_eq!(plan.laid.len() as u32 + plan.spare, felled_length(2) as u32);
    assert_eq!(plan.wood, BLOCK_LOG, "a tree of branches landed as something other than oak");
    for (_, block) in &plan.laid {
        assert_eq!(block_kind(*block), BLOCK_LOG);
        assert_ne!(block_axis(*block), Axis::Y, "a felled log landed standing");
    }
    assert_eq!(plan.twigs, 4, "the six-wide top and the limb are four twigs");
}

/// **A tree rooted in a hillside's lip falls from its flare and from its
/// foot alike.** Where the generator's slope wanted a lip under a trunk
/// of pieces, the cell is the trunk's own log instead
/// (`worldgen::lips`, "What stands on a lip"). Cut at that flare, the
/// tree over it comes down whole; cut at the piece over the flare, it
/// comes down and the flare stays in the ground as the stump.
#[test]
fn a_tree_rooted_in_a_lip_comes_down_whether_its_flare_or_its_foot_is_cut() {
    let g = 20;
    let pieces = [(0, g + 2, 0), (0, g + 3, 0), (0, g + 4, 0), (1, g + 3, 0), (2, g + 3, 0), (2, g + 4, 0)];
    // The ground cell under the tree is the flare, and it is cut.
    let flared = branch_tree(Wood::new(g)).put((0, g, 0), BLOCK_AIR);
    let plan = fell((0, g, 0), flared.look(), None);
    for piece in [(0, g + 1, 0)].iter().chain(&pieces) {
        assert!(plan.cleared.contains(piece), "cut at the flare, the piece at {piece:?} was left in the air");
    }
    // ...and the piece over it is cut, the flare standing.
    let flared = branch_tree(Wood::new(g)).put((0, g, 0), BLOCK_LOG).put((0, g + 1, 0), BLOCK_AIR);
    let plan = cut(&flared, 0, 0);
    for piece in &pieces {
        assert!(plan.cleared.contains(piece), "cut over the flare, the piece at {piece:?} was left in the air");
    }
    assert!(!plan.cleared.contains(&(0, g, 0)), "the flare went with the tree");
}

/// **The bug the player reported, against every tree the world grows
/// and every stage it grows through.**
///
/// "Ты когда ломаешься маленькое дерево снизу. Ломаю 3 сверху блок.
/// Листва остаётся. Снизу она пропадает." Break the bottom block of a
/// small tree and part of its crown came down while the rest of it
/// stayed in the air over the hole -- the near leaves gone and the far
/// ones hanging, which is worse than either on its own, because a
/// player cannot tell from it whether the game meant anything by it.
///
/// Two separate causes, both of them a box that was the wrong size:
///
/// * A young tree of five blocks (`branches::young_cells(5, 6, ..)`,
///   the stage a sapling grows into) is six sixteenths of wood at the
///   foot and thinner above, so every piece of it is a twig and not
///   one is a bough -- and the canopy box was gated on there being a
///   bough among what fell. Nothing outside a column of the stem came
///   down.
/// * A grown tree carries its crown out to `BRANCH_REACH`, five
///   columns, and the box was `CANOPY_RADIUS`, three. The outer rim of
///   every limb's clump hung.
///
/// The claim is the one a player can check by looking: **cut the foot
/// and not one leaf of that tree is left**. Stated over each leaf the
/// generator can dress a tree in (an oak, a birch, an apple, a maple
/// and an acacia -- see `is_canopy_of`, which is what makes one wood
/// wear several crowns), each of the four stages
/// (`branches::TREE_STAGES`), and a spread of variants, because the
/// shape is rolled: how many limbs, which way each turns, whether
/// there is a side shoot.
#[test]
fn a_small_tree_of_any_wood_and_any_age_cut_at_the_foot_leaves_no_leaf_in_the_air() {
    use primitive_shared::types::{
        is_leafy, BLOCK_APPLE_LEAVES, BLOCK_MAPLE_LEAVES,
    };
    use primitive_shared::worldgen::{tree_stage_cells, TREE_STAGES};

    let crowns = [
        BLOCK_LEAVES,
        BLOCK_BIRCH_LEAVES,
        BLOCK_APPLE_LEAVES,
        BLOCK_MAPLE_LEAVES,
        BLOCK_ACACIA_LEAVES,
    ];
    let mut trees = 0;
    for &leaves in &crowns {
        for stage in 0..TREE_STAGES {
            for variant in [0u32, 1, 2, 5, 11, 23, 47, 91, 0xBEEF, 0x5A91] {
                // Flat ground, so a limb is never refused for want of
                // air under it and the shape is the fullest the roll
                // can make.
                let Some(cells) = tree_stage_cells(stage, variant, leaves, |_, _| 0) else {
                    continue;
                };
                let mut world = Wood::new(20);
                for &((dx, dy, dz), id) in &cells {
                    world = world.put((dx, 20 + dy, dz), id);
                }
                // Read the leaves back out of the finished tree rather
                // than off the list: wood is written after leaves and
                // takes the cells they share (`branches::in_bark`), so
                // the list holds leaf cells that no longer hold a leaf.
                let standing: Vec<(i32, i32, i32)> = cells
                    .iter()
                    .map(|&(at, _)| (at.0, 20 + at.1, at.2))
                    .filter(|&at| world.look()(at.0, at.1, at.2).is_some_and(is_leafy))
                    .collect();
                assert!(!standing.is_empty(), "stage {stage} variant {variant} grew no leaves");

                let cut = world.put((0, 21, 0), BLOCK_AIR);
                let plan = fell((0, 21, 0), cut.look(), None);
                for leaf in &standing {
                    assert!(
                        plan.cleared.contains(leaf),
                        "a {} tree at stage {stage}, variant {variant}: the leaf at {leaf:?} \
                         was left hanging in the air after its foot was cut",
                        primitive_shared::types::block_name(leaves),
                    );
                }
                trees += 1;
            }
        }
    }
    assert!(trees >= 100, "only {trees} trees were actually built");
}

#[test]
fn a_prickly_pear_tree_cut_at_the_foot_takes_its_crown_and_lands_as_cactus_wood() {
    // The crown of a prickly pear is its clumps of pads (`opuntia`, "the
    // tree"), and a crown left on the limbs' air is the floating canopy
    // this module exists to remove. What lands is cactus wood: the trunk's
    // bark says so (`types::piece_log`), as a birch's says birch.
    use primitive_shared::types::{block_kind, BLOCK_CACTUS, BLOCK_CACTUS_LOG};
    let mut timber = 0;
    for stage in [0, 1, 2, 3, primitive_shared::opuntia::GIANT] {
        for variant in [0u32, 1, 8, 9, 0x40, 0x61, 0xBEEF] {
            let cells = primitive_shared::opuntia::tree_cells(stage, variant, |_, _| 0).unwrap();
            let mut world = Wood::new(20);
            for &((dx, dy, dz), id) in &cells {
                world = world.put((dx, 20 + dy, dz), id);
            }
            let crown: Vec<(i32, i32, i32)> = cells
                .iter()
                .filter(|&&(_, id)| block_kind(id) == BLOCK_CACTUS)
                .map(|&((x, y, z), _)| (x, 20 + y, z))
                .collect();
            let cut = world.put((0, 21, 0), BLOCK_AIR);
            // A shrub lifted onto one piece of stem has no tree to fell:
            // the clump on the stem stood on the cut, and comes down as
            // anything standing on a cut does (`collapse_unsupported`).
            if stage == 0 {
                assert!(!primitive_shared::types::can_grow_on(primitive_shared::opuntia::at_stage(primitive_shared::opuntia::Stage::Grown), BLOCK_AIR));
                continue;
            }
            let plan = fell((0, 21, 0), cut.look(), None);
            for clump in &crown {
                assert!(plan.cleared.contains(clump), "stage {stage} variant {variant}: the clump at {clump:?} was left in the air");
            }
            for &(_, id) in &plan.laid {
                assert_eq!(block_kind(id), BLOCK_CACTUS_LOG, "a prickly pear landed as {id:#x}");
                timber += 1;
            }
            if plan.spare > 0 {
                assert_eq!(plan.wood, BLOCK_CACTUS_LOG);
            }
        }
    }
    assert!(timber > 0, "no prickly pear landed any wood");
}

#[test]
fn cutting_through_a_limb_brings_down_the_limb_and_leaves_the_tree_standing() {
    // The case a trunk walk cannot see: the cut is in the air, beside
    // the trunk, and what hangs from it is sideways.
    let world = branch_tree(Wood::new(20)).put((1, 23, 0), BLOCK_AIR);
    let plan = fell((1, 23, 0), world.look(), None);
    assert!(plan.cleared.contains(&(2, 23, 0)) && plan.cleared.contains(&(2, 24, 0)), "the limb hangs on");
    for trunk in [(0, 21, 0), (0, 22, 0), (0, 23, 0), (0, 24, 0)] {
        assert!(!plan.cleared.contains(&trunk), "cutting a limb took the trunk at {trunk:?}");
    }
    assert!(plan.laid.is_empty() && plan.spare == 0, "a limb of twigs gave timber");
    assert_eq!(plan.twigs, 2);
}

#[test]
fn a_sapling_pulled_up_at_the_foot_falls_as_sticks() {
    use primitive_shared::types::branch;
    let world = Wood::new(20)
        .put((0, 22, 0), branch(4))
        .put((0, 23, 0), branch(2))
        .put((0, 24, 0), BLOCK_LEAVES);
    let plan = cut(&world, 0, 0);
    for cell in [(0, 22, 0), (0, 23, 0), (0, 24, 0)] {
        assert!(plan.cleared.contains(&cell), "the sapling's {cell:?} was left in the air");
    }
    assert!(plan.laid.is_empty() && plan.spare == 0, "a sapling gave a log");
    assert_eq!(sticks_from_twigs(plan.twigs), 1, "two twigs over the foot are one stick");
}

#[test]
fn a_branch_that_still_stands_on_something_is_not_felled() {
    // A limb propped on a pillar is held up, and a cut beside it
    // brings nothing down -- not even through the log walk after it.
    let world = branch_tree(Wood::new(20))
        .put((2, 21, 0), BLOCK_STONE)
        .put((2, 22, 0), BLOCK_STONE)
        .put((1, 23, 0), BLOCK_AIR);
    let plan = fell((1, 23, 0), world.look(), None);
    assert!(plan.is_empty(), "a propped limb fell: {plan:?}");
}

#[test]
fn cutting_the_base_brings_the_whole_trunk_down() {
    // The bug, stated: chopping the bottom block used to leave five
    // metres of trunk standing in the air with a canopy over it.
    let world = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    let plan = cut(&world, 0, 0);
    for n in 1..6 {
        assert!(
            plan.cleared.contains(&(0, 21 + n, 0)),
            "the log at y={} was left standing",
            21 + n
        );
    }
    assert!(plan.leaves > 0, "the canopy was left floating");
}

#[test]
fn what_lands_is_every_log_that_stood_and_still_has_its_bark() {
    // Both halves of what a fall does to a tree. It used to take the
    // bark as well, which threw away which tree you had cut and left
    // timber softer than the deadfall the generator scatters -- so
    // cutting a tree down yourself gave you *different wood* from
    // finding one already down. And it used to keep two thirds of
    // the trunk, which made cutting a tree down worth less than
    // cutting it apart.
    let world = Wood::new(20).tree(0, 0, 9).put((0, 21, 0), BLOCK_AIR);
    let plan = cut(&world, 0, 0);
    let logs = plan.laid.len() as u32 + plan.spare;
    assert_eq!(logs, 8, "eight logs stood over the cut of a nine-block trunk and the fall gave back {logs}");
    assert_eq!(plan.wood, BLOCK_LOG, "the plan forgot what wood it was");
    for (_, block) in &plan.laid {
        assert_eq!(block_kind(*block), BLOCK_LOG, "the fall stripped the bark");
        assert_ne!(block_axis(*block), Axis::Y, "a felled log landed standing");
    }
}

#[test]
fn a_birch_lands_as_birch_and_an_oak_as_oak() {
    // The point of keeping the bark: the two woods are still two
    // woods on the ground, and the drops match what was standing.
    let oak = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    let mut birch = Wood::new(20);
    for n in 1..6 {
        birch = birch.put((0, 21 + n, 0), BLOCK_BIRCH_LOG);
    }
    birch = birch.put((1, 26, 0), BLOCK_BIRCH_LEAVES);
    let felled_oak = cut(&oak, 0, 0);
    let felled_birch = cut(&birch, 0, 0);
    let kinds = |p: &Felled| -> Vec<BlockId> {
        p.laid.iter().map(|(_, b)| block_kind(*b)).collect()
    };
    assert!(kinds(&felled_oak).iter().all(|&k| k == BLOCK_LOG));
    assert!(kinds(&felled_birch).iter().all(|&k| k == BLOCK_BIRCH_LOG));
    assert_eq!(felled_oak.wood, BLOCK_LOG);
    assert_eq!(felled_birch.wood, BLOCK_BIRCH_LOG);
    assert_eq!(kinds(&felled_oak).len(), kinds(&felled_birch).len());
}

#[test]
fn a_tree_that_cannot_fall_still_gives_its_wood() {
    // Walled in on all four sides, three high: the turned tree can neither
    // lie down nor be lifted over the wall (`topple`), so it breaks up and
    // everything comes back as loose timber -- a tree that fell into a wall
    // and gave you nothing would be a tree nobody cuts twice.
    let mut world = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    for &(dx, dz) in &DIRECTIONS {
        for y in 21..=23 {
            world = world.put((dx, y, dz), BLOCK_STONE);
        }
    }
    let plan = cut(&world, 0, 0);
    assert_eq!(plan.laid, Vec::new(), "it laid a log through a wall");
    assert_eq!(plan.spare, felled_length(5) as u32, "a walled-in tree did not give back every log");
}

#[test]
fn a_felled_tree_falls_over_a_low_wall_and_rests_on_it() {
    // One stone high round the stump: the turned trunk clears it and lies on
    // it, as a trunk across a garden wall does.
    let mut world = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    for &(dx, dz) in &DIRECTIONS {
        world = world.put((dx, 21, dz), BLOCK_STONE);
    }
    let plan = cut(&world, 0, 0);
    assert_eq!(plan.laid.len(), 5, "the trunk did not come down whole: {:?}", plan.laid);
    assert!(plan.laid.iter().all(|&((_, y, _), _)| y == 22), "it did not lie on the wall: {:?}", plan.laid);
    assert_eq!(plan.spare, 0);
}

#[test]
fn the_same_tree_in_the_same_place_falls_the_same_way() {
    // Everything that decides is a fact about the world, so felling
    // is something a player can aim rather than something that
    // happens to them.
    let world = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    let a = cut(&world, 0, 0);
    let b = cut(&world, 0, 0);
    assert_eq!(a.laid, b.laid);
    assert!(!a.laid.is_empty());
    // All in a line, all at the stump's own height.
    for ((_, ly, _), _) in &a.laid {
        assert_eq!(*ly, 21, "a felled log floated or sank");
    }
}

#[test]
fn a_tree_falls_the_way_it_leans() {
    // The rule that makes it readable from the ground: the crown is
    // the part a player can see, so a tree whose crown hangs east
    // goes east. Every direction here has all the room and all the
    // ground it could want, so the lean is what is left to decide.
    let mut world = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    for ly in 25..=27 {
        for lz in -1..=1 {
            world = world.put((3, ly, lz), BLOCK_LEAVES);
            world = world.put((2, ly, lz), BLOCK_LEAVES);
        }
    }
    assert_eq!(direction_of(&cut(&world, 0, 0), (0, 0)), (1, 0), "it fell the wrong way");

    // ...and the mirror of it, so the test is about the lean rather
    // than about east.
    let mut west = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    for ly in 25..=27 {
        for lz in -1..=1 {
            west = west.put((-3, ly, lz), BLOCK_LEAVES);
            west = west.put((-2, ly, lz), BLOCK_LEAVES);
        }
    }
    assert_eq!(direction_of(&cut(&west, 0, 0), (0, 0)), (-1, 0));
}

#[test]
fn a_tree_would_rather_not_lie_out_over_a_hole() {
    // Room is not everything: a trunk laid across a pit is a trunk
    // hanging in the air. North has the ground dug out from under
    // it, so the tree goes east instead -- with no lean either way
    // to argue about.
    let mut world = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    for step in 1..=4 {
        world = world.put((0, 20, -step), BLOCK_AIR);
    }
    assert_eq!(direction_of(&cut(&world, 0, 0), (0, 0)), (1, 0));
}

#[test]
fn a_tree_with_a_choice_does_not_pick_the_cell_you_are_standing_in() {
    // The last tie-break, and the only one that knows a player
    // exists. It is last on purpose: a tree that always fell away
    // from you could never hurt you, and one that fell on you for no
    // reason you could see would be a trap.
    let world = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    // With nobody there it takes the first direction: north.
    assert_eq!(direction_of(&cut(&world, 0, 0), (0, 0)), (0, -1));
    // Stand in that cell and it takes the next one that is just as
    // good.
    let moved = cut_standing_at(&world, 0, 0, (0, -1));
    assert_ne!(direction_of(&moved, (0, 0)), (0, -1), "it fell on the feller");

    // ...but a tree with only one way to go still takes it, standing
    // there or not. This is the death in `lib::crush_anyone_under`.
    let mut boxed = Wood::new(20).tree(0, 0, 6).put((0, 21, 0), BLOCK_AIR);
    for &(dx, dz) in &[(0, -1), (1, 0), (-1, 0)] {
        boxed = boxed.put((dx, 21, dz), BLOCK_STONE);
    }
    let nowhere_else = cut_standing_at(&boxed, 0, 0, (0, 1));
    assert_eq!(
        direction_of(&nowhere_else, (0, 0)),
        (0, 1),
        "a tree with one way out refused to take it"
    );
}

#[test]
fn a_single_log_is_not_a_tree() {
    // One block somebody placed. Felling it would turn a block into
    // a different block for no reason anybody could explain.
    let world = Wood::new(20).put((0, 22, 0), BLOCK_STONE);
    assert!(cut(&world, 0, 0).is_empty());
    let bare = Wood::new(20);
    assert!(cut(&bare, 0, 0).is_empty());
}

#[test]
fn a_log_already_lying_down_is_not_felled_again() {
    // Deadfall is already fallen. Felling it would be a way to turn
    // one tree into two.
    let world = Wood::new(20).put((0, 22, 0), oriented(BLOCK_LOG, Axis::X));
    assert!(cut(&world, 0, 0).is_empty());
}

#[test]
fn felling_stops_at_the_edge_of_what_is_loaded() {
    // `None` is "not loaded", and writing into a chunk nobody has is
    // writing into a chunk the generator will paint over.
    let plan = fell((0, 21, 0), |_x, y, _z| (y < 24).then_some(BLOCK_LOG), None);
    assert!(
        plan.cleared.iter().all(|&(_, y, _)| y < 24),
        "it felled through the edge of the loaded world"
    );
}

#[test]
fn a_neighbouring_tree_keeps_its_leaves() {
    // Only this wood's canopy, and only within the radius the
    // generator plants one in. A wood is not one tree.
    let world = Wood::new(20).tree(0, 0, 6).tree(9, 0, 6);
    let plan = cut(&world, 0, 0);
    assert!(
        plan.cleared.iter().all(|&(cx, _, _)| cx < 9 - CANOPY_RADIUS),
        "felling one tree stripped its neighbour"
    );
}

#[test]
fn a_trunk_taller_than_anything_is_still_bounded() {
    // A column of logs somebody stacked to the roof of the world.
    let plan = fell(
        (0, 1, 0),
        |_x, y, _z| (0..CHUNK_SIZE_Y as i32).contains(&y).then_some(BLOCK_LOG),
        None,
    );
    assert!(
        plan.cleared.len() < 4096,
        "felling walked {} cells",
        plan.cleared.len()
    );
}

// ---- palms ----

/// The generator's palm `variant` leaning `lean`, rooted at (0, 0) on a
/// beach that falls away under its lean the way `worldgen::palm_lean`
/// chooses one: a column lower for each of the first three columns out
/// that way, then flat -- with the root's cell already cut.
fn a_palm_over_a_beach(variant: u32, (sx, sz): (i32, i32)) -> Wood {
    let mut beach = Wood::new(20);
    for cz in -12..=12 {
        for cx in -12..=12 {
            let out = (cx * sx + cz * sz).clamp(0, 3);
            for y in 21 - out..=20 {
                beach = beach.put((cx, y, cz), BLOCK_AIR);
            }
        }
    }
    for ((dx, dy, dz), id) in primitive_shared::worldgen::palm_cells(variant, (sx, sz)) {
        beach = beach.put((dx, 20 + dy, dz), id);
    }
    beach.put((0, 21, 0), BLOCK_AIR)
}

#[test]
fn a_leaning_palm_falls_the_way_it_leans_wherever_the_feller_stands() {
    // "падение пальм не зависит от их наклона". A palm leans over the fall
    // of its beach, so the ground rule sent every one along the shore or
    // inland. Every height and both bends, leaning each way, felled from
    // nowhere and from each side of the stump -- the lean side included,
    // where it falls on the feller: the lean is the thing a player can
    // see from the ground and stand clear of.
    let sides = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    for variant in [0u32, 0x11, 0x2, 0x3, 0x13] {
        for lean in sides {
            let beach = a_palm_over_a_beach(variant, lean);
            for feller in std::iter::once(None).chain(sides.into_iter().map(Some)) {
                let plan = fell((0, 21, 0), beach.look(), feller);
                let name = format!("palm {variant:#x} leaning {lean:?} felled from {feller:?}");
                assert!(!plan.laid.is_empty(), "{name} laid nothing");
                assert_eq!(direction_of(&plan, (0, 0)), lean, "{name} fell the wrong way");
                for &((lx, ly, lz), _) in &plan.laid {
                    assert!(lx * lean.0 + lz * lean.1 >= 0, "{name} laid a log behind its stump at {:?}", (lx, ly, lz));
                }
                // **Resting on the sand**: the palm comes down as the rigid
                // trunk that stood (`topple`), on its highest support and
                // out over the beach falling away from it -- it was laid a
                // log at a time down the slope once, a stair the trunk never
                // was. Something of it is on the sand.
                let resting = plan.laid.iter().any(|&((lx, ly, lz), _)| {
                    beach.look()(lx, ly - 1, lz).is_some_and(|b| !is_air(b))
                });
                assert!(resting, "{name} was left in the air: {:?}", plan.laid);
                assert_eq!(
                    plan.laid.len() as u32 + plan.spare,
                    felled_length(plan.cleared.iter().filter(|&&c| beach.look()(c.0, c.1, c.2).is_some_and(is_branch)).count() as i32) as u32,
                    "{name} lost timber following the slope"
                );
            }
        }
    }
}

#[test]
fn a_straight_palm_still_falls_by_room_and_ground() {
    // The other half: a palm with nothing to lean on is an oak to the four
    // rules, and on the same beach it does not lie out over the fall of it.
    let mut beach = Wood::new(20);
    for cz in -12..=12 {
        for cx in 1..=12 {
            for y in 21 - cx.min(3)..=20 {
                beach = beach.put((cx, y, cz), BLOCK_AIR);
            }
        }
    }
    let trunk = primitive_shared::worldgen::palm_cells(0, (1, 0))[0].1;
    for y in 21..=28 {
        beach = beach.put((0, y, 0), trunk);
    }
    beach = beach.put((0, 29, 0), primitive_shared::types::BLOCK_PALM_FRONDS).put((0, 21, 0), BLOCK_AIR);
    let plan = fell((0, 21, 0), beach.look(), None);
    assert_ne!(direction_of(&plan, (0, 0)), (1, 0), "a straight palm lay out over the fall of the beach");
    assert!(plan.laid.iter().all(|&((_, ly, _), _)| ly == 21), "a straight palm's logs left the stump's height");
}

// ---- what a real tree gives ----

/// One tree the generator grew, felled from its foot: how many cells of
/// timber it stood in, and how many logs the fall handed back.
#[derive(Debug, Clone, Copy)]
struct Yield {
    timber: u32,
    logs: u32,
}

/// Is this a cell a player would call a log of a tree: a log, standing
/// or lying (an old tree's limbs lie), or a piece of branch that gives a
/// log when cut?
fn is_timber(block: BlockId) -> bool {
    use primitive_shared::types::{block_drop, is_branch, BLOCK_STICK};
    primitive_shared::wood::is_log(block)
        || (is_branch(block) && block_drop(block).is_some_and(|drop| drop != BLOCK_STICK))
}

/// Fells up to `want` trees of `biome` in a world of `zone`, found along
/// the generator's own transect, and says what each gave.
///
/// **The tree is the timber joined to its root**, walked through every
/// cell touching another (an acacia's limb steps across a corner), and
/// stopped at timber lying on the ground more than a column from the
/// root: that is another tree's foot, or deadfall. A wood's crowns touch,
/// so asking for lone trees found almost none -- one in a forest.
fn fell_real_trees(
    zone: primitive_shared::worldgen::Zone,
    biome: primitive_shared::worldgen::Biome,
    want: usize,
) -> Vec<Yield> {
    use primitive_shared::types::{
        is_branch, Chunk, ChunkPos, BLOCK_ASH, BLOCK_DIRT, BLOCK_GRASS, BLOCK_SAND, BLOCK_SNOW, CHUNK_SIZE_X,
    };
    use primitive_shared::worldgen::{Preset, WorldGen, BRANCH_REACH};

    let gen = WorldGen::with_zone(12345, Preset::Normal, zone);
    let side = CHUNK_SIZE_X as i32;
    let reach = BRANCH_REACH.max(ACACIA_REACH) + 1;
    let mut out = Vec::new();
    let mut places = 0;
    'search: for cz in (-360..360).step_by(4) {
        for cx in (-160..160).step_by(5) {
            if out.len() >= want || places >= 24 {
                break 'search;
            }
            if gen.biome_at(cx * side + 8, cz * side + 8) != biome {
                continue;
            }
            places += 1;
            let mut near: Vec<Chunk> = Vec::new();
            for dz in -1..=1 {
                for dx in -1..=1 {
                    near.push(gen.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
                }
            }
            let at = |x: i32, y: i32, z: i32| -> Option<BlockId> {
                if !(0..3 * side).contains(&x) || !(0..3 * side).contains(&z) || !(0..CHUNK_SIZE_Y as i32).contains(&y) {
                    return None;
                }
                let chunk = &near[((z / side) * 3 + x / side) as usize];
                Some(chunk.get((x % side) as usize, y as usize, (z % side) as usize))
            };
            let on_ground = |x: i32, y: i32, z: i32| {
                at(x, y - 1, z).is_some_and(|b| {
                    // As what the ground stands in for: a dead forest's
                    // andosol is earth (`ground::as_common`).
                    matches!(
                        primitive_shared::ground::as_common(b),
                        BLOCK_GRASS
                            | BLOCK_DIRT
                            | BLOCK_ASH
                            | BLOCK_SAND
                            | BLOCK_SNOW
                            | BLOCK_STONE
                            | primitive_shared::types::BLOCK_SANDY_SOIL
                            | primitive_shared::types::BLOCK_DRY_TURF
                    )
                })
            };
            // A sapling's stem is twigs, sticks to a hand: not a tree to fell.
            let rooted = |x: i32, y: i32, z: i32| {
                at(x, y, z).is_some_and(|b| (is_standing_trunk(b) || is_branch(b)) && is_timber(b)) && on_ground(x, y, z)
            };
            // One tree in a place in three chunks' middle, so every tree
            // is whole inside the three.
            for lz in (side + 1)..(2 * side - 1) {
                for lx in (side + 1)..(2 * side - 1) {
                    if out.len() >= want {
                        break 'search;
                    }
                    let Some(ly) = (1..CHUNK_SIZE_Y as i32).find(|&ly| rooted(lx, ly, lz)) else {
                        continue;
                    };
                    if gen.biome_at((cx - 1) * side + lx, (cz - 1) * side + lz) != biome {
                        continue;
                    }
                    // Not the second column of an old tree's bole.
                    if rooted(lx - 1, ly, lz) || rooted(lx, ly, lz - 1) || rooted(lx - 1, ly, lz - 1) {
                        continue;
                    }
                    let mut seen = std::collections::HashSet::new();
                    let mut frontier = vec![(lx, ly, lz)];
                    seen.insert((lx, ly, lz));
                    while let Some((x, y, z)) = frontier.pop() {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                for dx in -1..=1 {
                                    let n = (x + dx, y + dy, z + dz);
                                    if (n.0 - lx).abs() > reach || (n.2 - lz).abs() > reach || n.1 < ly || seen.contains(&n) {
                                        continue;
                                    }
                                    if !at(n.0, n.1, n.2).is_some_and(is_timber) {
                                        continue;
                                    }
                                    let foreign = on_ground(n.0, n.1, n.2) && ((n.0 - lx).abs() > 1 || (n.2 - lz).abs() > 1);
                                    if foreign {
                                        continue;
                                    }
                                    seen.insert(n);
                                    frontier.push(n);
                                }
                            }
                        }
                    }
                    // **Chopped as a player chops**: the lowest piece of
                    // the tree still standing, over and over, each cut
                    // worth what that piece drops by hand and each fall
                    // worth what it lays and spares, until none of the
                    // tree is left standing. A tree on two feet falls
                    // from the second cut, not the first, and a count
                    // that cut only one foot would say it gave nothing.
                    let mut edits: HashMap<(i32, i32, i32), BlockId> = HashMap::new();
                    let mut logs = 0u32;
                    for _ in 0..seen.len() {
                        let now = |x: i32, y: i32, z: i32| edits.get(&(x, y, z)).copied().or_else(|| at(x, y, z));
                        let Some(&cut_at) = seen
                            .iter()
                            .filter(|c| now(c.0, c.1, c.2).is_some_and(is_timber))
                            .min_by_key(|c| (c.1, c.0, c.2))
                        else {
                            break;
                        };
                        let piece = now(cut_at.0, cut_at.1, cut_at.2).unwrap_or(BLOCK_AIR);
                        if primitive_shared::types::block_drop(piece).is_some_and(|d| d != primitive_shared::types::BLOCK_STICK) {
                            logs += 1;
                        }
                        edits.insert(cut_at, BLOCK_AIR);
                        let plan = fell(cut_at, |x, y, z| edits.get(&(x, y, z)).copied().or_else(|| at(x, y, z)), None);
                        logs += plan.laid.len() as u32 + plan.spare;
                        for cell in plan.cleared {
                            edits.insert(cell, BLOCK_AIR);
                        }
                        // What was laid is on the ground as timber a
                        // player carries off, counted above -- not more
                        // tree to cut.
                        for (cell, _) in plan.laid {
                            edits.insert(cell, BLOCK_AIR);
                        }
                    }
                    out.push(Yield { timber: seen.len() as u32, logs });
                }
            }
        }
    }
    out
}

/// What felling gives, tree by tree, for every wood the generator grows.
///
/// ```text
/// cargo test -p primitive_server --lib -- --ignored --nocapture what_felling_gives
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_felling_gives() {
    use primitive_shared::worldgen::{Biome, Zone};
    for (zone, biome) in [
        (Zone::Temperate, Biome::Forest),
        (Zone::Temperate, Biome::BirchForest),
        (Zone::Temperate, Biome::Plains),
        (Zone::Temperate, Biome::Swamp),
        (Zone::Temperate, Biome::DeadForest),
        (Zone::North, Biome::Taiga),
        (Zone::North, Biome::Tundra),
        (Zone::Tropics, Biome::Savanna),
        (Zone::DryBelt, Biome::Desert),
    ] {
        let trees = fell_real_trees(zone, biome, 12);
        let timber: u32 = trees.iter().map(|t| t.timber).sum();
        let logs: u32 = trees.iter().map(|t| t.logs).sum();
        let each: Vec<String> = trees.iter().map(|t| format!("{}/{}", t.logs, t.timber)).collect();
        println!(
            "{biome:?} ({zone:?}): {} trees, {timber} cells of timber, {logs} logs -- logs/timber each: {}",
            trees.len(),
            each.join(" ")
        );
    }
}

#[test]
fn a_fall_gives_back_every_log_it_was() {
    assert_eq!(felled_length(0), 0);
    for pieces in 1..=4 * MAX_TRUNK {
        assert_eq!(felled_length(pieces), pieces, "a fall of {pieces} logs lost some of them");
    }
}

/// **The report, against the trees the world grows.** "С огромного
/// дерева падает 3-4 бревна": every wood in every zone that grows one,
/// chopped down the way a player chops (see `fell_real_trees`), gives at
/// least a log for every cell of timber it stood in. Measured before the
/// fall stopped keeping two thirds, the same trees gave 170 logs for 254
/// cells in an oak wood, 213 for 317 in the taiga, 233 for 323 on the
/// savanna -- see `what_felling_gives`.
#[test]
fn every_tree_the_world_grows_gives_a_log_for_every_log_it_stood_in() {
    use primitive_shared::worldgen::{Biome, Zone};
    for (zone, biome) in [
        (Zone::Temperate, Biome::Forest),
        (Zone::Temperate, Biome::BirchForest),
        (Zone::Temperate, Biome::Swamp),
        (Zone::Temperate, Biome::DeadForest),
        (Zone::North, Biome::Taiga),
        (Zone::Tropics, Biome::Savanna),
        (Zone::DryBelt, Biome::Desert),
    ] {
        let trees = fell_real_trees(zone, biome, 6);
        assert!(trees.len() >= 3, "only {} trees of {biome:?} found to fell", trees.len());
        for tree in trees {
            assert!(
                tree.logs >= tree.timber,
                "a tree of {biome:?} standing in {} cells of timber gave {} logs",
                tree.timber,
                tree.logs
            );
        }
    }
}

/// An old tree's bole, four columns of `height` on the ground at (0, 0)
/// to (1, 1), a limb of three lying logs out of it to +X five up, and a
/// crown over the top as wide as an old tree's.
fn old_tree(height: i32) -> Wood {
    let mut world = Wood::new(20);
    let top = 20 + height;
    for ly in top - 2..=top + 1 {
        for lz in -3..=4 {
            for lx in -3..=4 {
                world = world.put((lx, ly, lz), BLOCK_LEAVES);
            }
        }
    }
    for (bx, bz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        for n in 1..=height {
            world = world.put((bx, 20 + n, bz), BLOCK_LOG);
        }
    }
    for n in 2..=4 {
        world = world.put((n, 26, 0), oriented(BLOCK_LOG, Axis::X));
    }
    world
}

#[test]
fn an_old_tree_stands_until_the_last_foot_of_its_bole_is_cut_and_then_comes_down_whole() {
    let mut world = old_tree(10);
    let feet = [(0, 0), (1, 0), (0, 1)];
    for (n, &(fx, fz)) in feet.iter().enumerate() {
        world = world.put((fx, 21, fz), BLOCK_AIR);
        let plan = cut(&world, fx, fz);
        assert!(plan.is_empty(), "the bole fell with {} of its four feet cut: {plan:?}", n + 1);
    }
    world = world.put((1, 21, 1), BLOCK_AIR);
    let plan = cut(&world, 1, 1);
    for (bx, bz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        for y in 22..=30 {
            assert!(plan.cleared.contains(&(bx, y, bz)), "the bole's log at {:?} was left in the air", (bx, y, bz));
        }
    }
    for n in 2..=4 {
        assert!(plan.cleared.contains(&(n, 26, 0)), "the limb's log at {:?} was left hanging", (n, 26, 0));
    }
    for leaf in [(-3, 29, -3), (4, 31, 4)] {
        assert!(plan.cleared.contains(&leaf), "the crown's leaf at {leaf:?} was left in the air");
    }
    assert_eq!(
        plan.laid.len() as u32 + plan.spare,
        4 * 9 + 3,
        "a bole of four nine-log columns and a limb of three gave back another number"
    );
    // Laid as the bole it was, turned over whole: the four columns and the
    // limb, a beam two logs by two, not a lane of nine and the rest spare.
    assert_eq!(plan.laid.len(), 4 * 9 + 3, "the bole did not come down whole: {} laid", plan.laid.len());
}

#[test]
fn two_trees_rooted_side_by_side_are_not_a_bole() {
    // A wood's spacing puts two trunks on neighbouring columns now and
    // then. Only a square of four is an old tree, so cutting one of a
    // pair still fells it.
    let world = Wood::new(20).tree(0, 0, 6).tree(1, 0, 6).put((0, 21, 0), BLOCK_AIR);
    let plan = cut(&world, 0, 0);
    assert!(plan.cleared.contains(&(0, 26, 0)), "a tree beside another did not fall");
    assert!(!plan.cleared.contains(&(1, 26, 0)), "felling one tree of a pair took the other");
}

/// A tree at the top of a hillside: lips down to a field a block lower to
/// the east (`worldgen::lips`), and stones on its other three sides.
fn on_a_terrace_edge() -> Wood {
    let g = 20;
    let mut world = Wood::new(g).tree(0, 0, 6);
    for z in -3..=3 {
        for (x, quarters) in [(1, 3u8), (2, 2), (3, 1)] {
            world = world.put((x, g, z), primitive_shared::dig::lowered(primitive_shared::types::BLOCK_GRASS, quarters));
        }
        for x in 4..=10 {
            world = world.put((x, g, z), BLOCK_AIR);
        }
    }
    world.put((-1, g + 1, 0), BLOCK_STONE).put((0, g + 1, -1), BLOCK_STONE).put((0, g + 1, 1), BLOCK_STONE)
}

#[test]
fn a_tree_felled_down_a_hillside_lies_whole_on_its_highest_ground_and_leaves_the_lips_under_it_lips() {
    let world = on_a_terrace_edge();
    let plan = cut(&world, 0, 0);
    assert_eq!(plan.toward, (1, 0));
    let laid: Vec<(i32, i32, i32)> = plan.laid.iter().map(|&(cell, _)| cell).collect();
    // Five logs over the cut (`Wood::tree` counts the cut log in its six),
    // turned over whole and dropped a cell onto the lips: a rigid trunk rests
    // on its highest ground and reaches out over the step past it.
    assert_eq!(laid, vec![(1, 21, 0), (2, 21, 0), (3, 21, 0), (4, 21, 0), (5, 21, 0)]);
    assert_eq!(plan.drop, -1);
    // The three logs over the lips rest on them and write nothing into their
    // cells: the plan's logs are all a landing writes (`lib::land_trees`), and
    // the lips used to be packed into whole blocks for good -- "падающее
    // дерево заменяет плавные переходы под собой на полные блоки".
    for x in 1..=3 {
        assert!(!laid.contains(&(x, 20, 0)), "the trunk was laid into the lip at x {x}");
    }
}

#[test]
fn a_felled_tree_comes_to_rest_on_a_lip_in_its_lane_and_leaves_it_a_lip() {
    // A lip at the stump's height in the lane: the turned trunk meets it
    // before the ground and rests on it, and the lip under the log is left a
    // lip rather than packed whole.
    let g = 20;
    let mut world = Wood::new(g).tree(0, 0, 4).put((-1, g + 1, 0), BLOCK_STONE).put((0, g + 1, -1), BLOCK_STONE).put((0, g + 1, 1), BLOCK_STONE);
    world = world.put((2, g + 1, 0), primitive_shared::dig::lowered(primitive_shared::types::BLOCK_GRASS, 1));
    let plan = cut(&world, 0, 0);
    let laid: Vec<(i32, i32, i32)> = plan.laid.iter().map(|&(cell, _)| cell).collect();
    assert_eq!(laid, vec![(1, 22, 0), (2, 22, 0), (3, 22, 0)], "the trunk went through the lip or past it");
    assert!(!laid.contains(&(2, 21, 0)), "the trunk was laid into the lip");
}

#[test]
fn a_tree_felled_into_fallen_snow_lies_on_the_ground_under_it_and_leaves_no_snow_blocks() {
    // A winter clearing: a half of snow on every cell of the lane. The trunk
    // used to stop on the drift and pack it into whole snow blocks no thaw
    // takes (`types::layer_placement`).
    let g = 20;
    let mut world = Wood::new(g).tree(0, 0, 4).put((-1, g + 1, 0), BLOCK_STONE).put((0, g + 1, -1), BLOCK_STONE).put((0, g + 1, 1), BLOCK_STONE);
    for x in 1..=5 {
        world = world.put((x, g + 1, 0), primitive_shared::dig::lowered(primitive_shared::types::BLOCK_SNOW, 2));
    }
    let plan = cut(&world, 0, 0);
    let laid: Vec<(i32, i32, i32)> = plan.laid.iter().map(|&(cell, _)| cell).collect();
    assert_eq!(laid, vec![(1, 21, 0), (2, 21, 0), (3, 21, 0)], "the trunk did not come down through the snow onto the ground");
}

/// **The picture of the fall ends on the cells the server lays**, worked out
/// from the plan the way `lib::fell_tree` sends it: every laid log's last pose
/// is its own cell, unturned, and it starts in the trunk the axe cut.
#[test]
fn the_fall_a_client_draws_ends_on_exactly_the_logs_the_plan_lays() {
    let world = on_a_terrace_edge();
    let plan = cut(&world, 0, 0);
    let fall = primitive_shared::fall::TreeFall {
        stump: (0, 21, 0),
        toward: (plan.toward.0 as i8, plan.toward.1 as i8),
        drop: plan.drop as i8,
        laid: plan.laid.clone(),
        falling: Vec::new(),
    };
    for &(cell, _) in &plan.laid {
        let pose = fall.laid_pose(cell, primitive_shared::fall::FALL_SECONDS);
        assert_eq!(pose.rotation, primitive_shared::fall::IDENTITY);
        assert_eq!(pose.centre, [f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5]);
        let stood = fall.stood_at(cell);
        assert!(plan.cleared.contains(&stood), "the log at {cell:?} is drawn falling from {stood:?}, which was not the trunk");
    }
}
