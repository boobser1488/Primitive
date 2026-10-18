//! What a fire leaves of a tree once it is out (`burnt_tree`): the plan, and
//! the world after it -- nothing standing on nothing, nothing through a wall
//! or a player, a mess of heights and sides rather than a row of poles.

use super::*;
use primitive_shared::snag::Fate;
use primitive_shared::types::{
    block_axis, branch_width, in_bark_of, is_bough, is_leafy, is_twig, oriented, BLOCK_AIR, BLOCK_BIRCH_LEAVES,
    BLOCK_BURNING_LOG, BLOCK_CHARRED_LOG, BLOCK_CHARRED_PLANKS, BLOCK_STONE,
};

type Cell = (i32, i32, i32);

const G: i32 = 20;

/// Flat stone under `G`, and what has been put.
#[derive(Default, Clone)]
struct Burn {
    cells: HashMap<Cell, BlockId>,
}

impl Burn {
    fn get(&self, (x, y, z): Cell) -> BlockId {
        self.cells.get(&(x, y, z)).copied().unwrap_or(if y <= G { BLOCK_STONE } else { BLOCK_AIR })
    }

    fn look(&self) -> impl Fn(i32, i32, i32) -> Option<BlockId> + '_ {
        move |x, y, z| (0..CHUNK_SIZE_Y as i32).contains(&y).then(|| self.get((x, y, z)))
    }

    fn put(&mut self, at: Cell, block: BlockId) {
        self.cells.insert(at, block);
    }

    /// A conifer's trunk as a fire leaves it: `height` charred cubes on end.
    fn burnt_conifer(&mut self, (x, z): (i32, i32), height: i32) {
        for k in 0..height {
            self.put((x, G + 1 + k, z), oriented(BLOCK_CHARRED_LOG, Axis::Y));
        }
    }

    /// A grown tree of branches, as the generator grows it, as a fire leaves
    /// it: its boughs charred where they stood, its twigs and leaves gone.
    fn burnt_broadleaf(&mut self, (x, z): (i32, i32), variant: u32, leaves: BlockId) {
        let cells = primitive_shared::worldgen::tree_stage_cells(3, variant, leaves, |_, _| 0).expect("a grown tree");
        for ((dx, dy, dz), id) in cells {
            let at = (x + dx, G + dy, z + dz);
            if is_bough(id) {
                self.put(at, in_bark_of(id, BLOCK_CHARRED_LOG));
            } else if is_twig(id) || is_leafy(id) {
                self.put(at, BLOCK_AIR);
            }
        }
    }

    /// What `lib::settle_burnt_trees` does with a plan, and what
    /// `land_trees` does when the fall is over.
    fn apply(&mut self, burnt: &Burnt) {
        for &(at, block) in &burnt.dressed {
            self.put(at, block);
        }
        if let Some((_, plan)) = &burnt.fall {
            for &at in &plan.cleared {
                self.put(at, BLOCK_AIR);
            }
            for &(at, block) in &plan.laid {
                self.put(at, block);
            }
        }
    }

    /// Every cell of wood -- a piece, or a log either way up -- that is not
    /// joined, face to face through wood, to something solid that is not
    /// wood: what is hanging in the air.
    fn hanging(&self) -> Vec<Cell> {
        let is_wood = |b: BlockId| is_branch(b) || block_kind(b) == BLOCK_CHARRED_LOG;
        let wood: HashSet<Cell> = self.cells.iter().filter(|&(_, &b)| is_wood(b)).map(|(&c, _)| c).collect();
        let mut held: HashSet<Cell> = wood
            .iter()
            .copied()
            .filter(|&(x, y, z)| {
                let under = self.get((x, y - 1, z));
                !is_wood(under) && is_collidable(under)
            })
            .collect();
        let mut walk: Vec<Cell> = held.iter().copied().collect();
        while let Some((x, y, z)) = walk.pop() {
            for (dx, dy, dz) in FACES {
                let near = (x + dx, y + dy, z + dz);
                if wood.contains(&near) && held.insert(near) {
                    walk.push(near);
                }
            }
        }
        let mut loose: Vec<Cell> = wood.difference(&held).copied().collect();
        loose.sort_unstable();
        loose
    }
}

/// The feet of a grove: a tree every four cells, in rows that are not rows.
fn grove_feet() -> Vec<(i32, i32)> {
    (0..6).flat_map(|i| (0..5).map(move |j| (i * 5 - 12 + j % 2, j * 5 - 10))).collect()
}

/// **A burnt conifer snaps or goes over, and nothing it leaves hangs.**
/// Thirty firs of twelve, each settled alone on open ground: a snag stands
/// as tall as its fate says, tapered, with bare branches joined to it and
/// its broken top lying beside it; a fallen one leaves its stump and lies as
/// every piece of charred log it was above that. Across the thirty, both
/// fates and at least three sides.
#[test]
fn a_burnt_fir_snaps_or_goes_over_and_nothing_it_leaves_hangs() {
    let height = 12;
    let mut falls = 0;
    let mut snags = 0;
    let mut sides = HashSet::new();
    let mut keeps = HashSet::new();
    for (x, z) in grove_feet() {
        let mut world = Burn::default();
        world.burnt_conifer((x, z), height);
        let foot = (x, G + 1, z);
        let burnt = burnt_tree((x, G + 5, z), world.look(), |_| false).expect("a burnt fir was not settled");
        assert_eq!(burnt.foot, foot);
        world.apply(&burnt);
        assert!(world.hanging().is_empty(), "a fir at {foot:?} ({:?}) left wood in the air: {:?}", burnt.fate, world.hanging());
        let standing = (0..).take_while(|&k| is_branch(world.get((x, G + 1 + k, z)))).count() as i32;
        match burnt.fate {
            Fate::Falls { stump, toward } => {
                falls += 1;
                sides.insert(toward);
                assert_eq!(standing, stump, "the stump at {foot:?}");
                let (_, plan) = burnt.fall.as_ref().expect("a fallen fir with no fall");
                assert_eq!(plan.laid.len() as i32, height - stump, "a fallen fir lost wood");
                for &(at, block) in &plan.laid {
                    assert_eq!(block_kind(block), BLOCK_CHARRED_LOG, "a fallen fir lies as {block}");
                    assert_ne!(block_axis(block), Axis::Y, "a log of a fallen fir at {at:?} stands up");
                    assert_eq!(at.1, G + 1, "a fallen fir lies off the ground at {at:?}");
                }
            }
            Fate::Snaps { keep, toward } => {
                snags += 1;
                keeps.insert(keep);
                assert_eq!(standing, keep, "a snag at {foot:?}");
                assert_eq!(branch_width(world.get(foot)), Some(14), "a snag's foot is not a trunk's width");
                assert_eq!(
                    branch_width(world.get((x, G + keep, z))),
                    Some(primitive_shared::snag::trunk_width(keep, height)),
                    "a snag's top is not as wide as the tree was there"
                );
                let branches = world
                    .cells
                    .iter()
                    .filter(|&(&(cx, _, cz), &b)| (cx, cz) != (x, z) && is_branch(b))
                    .count();
                assert!(branches >= 1, "a snag of {keep} at {foot:?} stands with no branches");
                if keep < height {
                    sides.insert(toward);
                    let (_, plan) = burnt.fall.as_ref().expect("a snapped fir's top did not come down");
                    assert_eq!(plan.laid.len() as i32, height - keep, "a snapped top lost wood");
                }
            }
        }
    }
    assert!(falls >= 4 && snags >= 4, "{falls} fell and {snags} stood");
    assert!(sides.len() >= 3, "the grove went over only {sides:?}");
    assert!(keeps.len() >= 4, "the snags stand at only {keeps:?}");
}

/// **A burnt oak and a burnt birch the generator grew** are settled the same
/// way: whatever stays is joined to the foot, whatever came down lies.
#[test]
fn a_burnt_oak_or_birch_leaves_nothing_in_the_air_whatever_its_fate() {
    let mut fates = HashSet::new();
    for (k, (x, z)) in grove_feet().into_iter().enumerate() {
        for (variant, leaves) in [(k as u32 * 7 + 1, BLOCK_LEAVES), (k as u32 * 11 + 3, BLOCK_BIRCH_LEAVES)] {
            let mut world = Burn::default();
            world.burnt_broadleaf((x, z), variant, leaves);
            assert!(world.hanging().is_empty(), "the burnt {variant} hung before it was settled: {:?}", world.hanging());
            let Some(burnt) = burnt_tree((x, G + 1, z), world.look(), |_| false) else {
                // A trunk that burnt to under three pieces stands as it is.
                continue;
            };
            fates.insert(std::mem::discriminant(&burnt.fate));
            world.apply(&burnt);
            assert!(
                world.hanging().is_empty(),
                "a {} {variant} at {:?} ({:?}) left wood in the air: {:?}",
                primitive_shared::types::block_name(leaves),
                burnt.foot,
                burnt.fate,
                world.hanging()
            );
        }
    }
    assert_eq!(fates.len(), 2, "every burnt broadleaf met one fate");
}

/// **Nothing is decided while anything of the tree is still alight.**
#[test]
fn a_tree_still_burning_is_left_to_burn() {
    let mut world = Burn::default();
    world.burnt_conifer((0, 0), 10);
    world.put((0, G + 7, 0), oriented(BLOCK_BURNING_LOG, Axis::Y));
    assert_eq!(burnt_tree((0, G + 2, 0), world.look(), |_| false), None);
}

/// **A burnt cabin is not a wood**: a column of charred logs with a log or a
/// board beside it is a wall's corner and is left as the fire left it.
#[test]
fn a_column_of_char_in_a_burnt_wall_is_not_taken_for_a_tree() {
    for beside in [oriented(BLOCK_CHARRED_LOG, Axis::Y), BLOCK_CHARRED_PLANKS, BLOCK_LOG] {
        let mut world = Burn::default();
        world.burnt_conifer((0, 0), 6);
        world.put((1, G + 3, 0), beside);
        world.put((1, G + 4, 0), beside);
        assert_eq!(burnt_tree((0, G + 1, 0), world.look(), |_| false), None, "beside {beside}");
    }
    // ...but one burnt trunk fallen against the foot of another does not make
    // the standing one a wall.
    let mut world = Burn::default();
    world.burnt_conifer((0, 0), 6);
    world.put((1, G + 1, 0), oriented(BLOCK_CHARRED_LOG, Axis::X));
    assert!(burnt_tree((0, G + 1, 0), world.look(), |_| false).is_some(), "a log lying at its foot made a fir a wall");
    // ...nor a second trunk come down across the first, a cell higher.
    world.put((0, G + 2, 1), oriented(BLOCK_CHARRED_LOG, Axis::Z));
    assert!(burnt_tree((0, G + 1, 0), world.look(), |_| false).is_some(), "two fallen trunks made a fir a wall");
    // A wall of logs laid lying up three courses beside it is a wall.
    world.put((-1, G + 3, 0), oriented(BLOCK_CHARRED_LOG, Axis::Z));
    assert_eq!(burnt_tree((0, G + 1, 0), world.look(), |_| false), None, "a corner post of a lying-log wall was taken for a tree");
}

/// **A burnt tree does not come down on a player.** With somebody standing
/// where it would have lain, it lies somewhere else or stays up -- never in a
/// cell a body is in -- and with somebody all round it, it stays up whole.
#[test]
fn a_burnt_tree_never_comes_to_rest_where_a_player_stands() {
    let mut tried = 0;
    for (x, z) in grove_feet() {
        let mut world = Burn::default();
        world.burnt_conifer((x, z), 9);
        let free = burnt_tree((x, G + 1, z), world.look(), |_| false).expect("settled");
        let Some((_, plan)) = &free.fall else {
            continue;
        };
        tried += 1;
        // Somebody standing, feet to head, where the middle of it would lie.
        let (bx, _, bz) = plan.laid[plan.laid.len() / 2].0;
        let body = |c: Cell| (c.0, c.2) == (bx, bz) && (G + 1..=G + 3).contains(&c.1);
        let kept = burnt_tree((x, G + 1, z), world.look(), body).expect("settled");
        if let Some((_, plan)) = &kept.fall {
            assert!(
                plan.laid.iter().all(|&(c, _)| !body(c)),
                "the tree at {:?} came to rest in the player at {:?}",
                (x, z),
                (bx, bz)
            );
        }
        assert!(kept.dressed.iter().all(|&(c, _)| !body(c)), "a branch grew into the player");
        // Somebody all round it: it does not come down at all.
        let ring = |c: Cell| (c.0 - x).abs() <= 12 && (c.2 - z).abs() <= 12 && (c.0, c.2) != (x, z) && c.1 <= G + 3;
        let stays = burnt_tree((x, G + 1, z), world.look(), ring).expect("settled");
        assert_eq!(stays.fall, None, "a tree ringed by players came down");
        assert!(matches!(stays.fate, Fate::Snaps { keep: 9, .. }), "it stood, but not whole: {:?}", stays.fate);
    }
    assert!(tried >= 4, "only {tried} of the grove came down at all");
}

/// **...nor through a wall.** A burnt tree walled on the side its fate sends
/// it lies another way, by the felling's own rule that a lane ends at a wall,
/// and never in the wall.
#[test]
fn a_burnt_tree_does_not_fall_through_a_wall() {
    let mut walled_off = 0;
    for (x, z) in grove_feet() {
        let mut world = Burn::default();
        world.burnt_conifer((x, z), 8);
        let free = burnt_tree((x, G + 1, z), world.look(), |_| false).expect("settled");
        let (Fate::Falls { .. }, Some((_, plan))) = (free.fate, &free.fall) else {
            continue;
        };
        walled_off += 1;
        let (dx, dz) = plan.toward;
        for y in G + 1..=G + 12 {
            for across in -1..=1 {
                world.put((x + 2 * dx + across * dz, y, z + 2 * dz + across * dx), BLOCK_STONE);
            }
        }
        let walled = burnt_tree((x, G + 1, z), world.look(), |_| false).expect("settled");
        if let Some((_, plan)) = &walled.fall {
            for &(at, _) in &plan.laid {
                assert_ne!(world.get(at), BLOCK_STONE, "a burnt tree lies in the wall at {at:?}");
            }
            assert_ne!(plan.toward, (dx, dz), "it fell into the wall");
        }
        world.apply(&walled);
        assert!(world.hanging().is_empty(), "the walled tree left wood in the air: {:?}", world.hanging());
    }
    assert!(walled_off >= 2, "only {walled_off} of the grove fell to be walled off");
}
