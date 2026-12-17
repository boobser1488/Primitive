//! Branching trees: wood of more than one thickness, and the saplings
//! that grow on the same logic.
//!
//! Every ordinary world grows its broadleaf trees, birches, acacias and
//! baobabs this way (`Preset::grows_branches`). They began as an experiment
//! behind a world type of their own and became the world when the player
//! asked for it. Firs are still columns of log cubes, and the test field
//! builds its own.
//!
//! **The birch came last, and in its own bark.** "у березы нету веток": a
//! birch wood was the one broadleaf wood still made of log cubes, standing
//! beside oaks of limbs and twigs. It is a slender stem of pieces now, with
//! short upturned limbs and leaves hanging off their ends (`birch_tree_cells`),
//! and its pieces are white: the width steps above the oak's carry the bark
//! (`types::birch_branch`), so it fells as birch timber and a sapling of it
//! grows into a birch.
//!
//! ## What a branching tree is
//!
//! A trunk that is thick at the foot and thinner up the stem, three or four
//! limbs off its upper half that thin again as they reach out and turn up
//! at the tip, a leader twig out of the top, and a clump of leaves over the
//! crown and over every tip. The pieces are `types::BLOCK_BOUGH` (eight
//! sixteenths and up: timber, an axe, a log) and `types::BLOCK_TWIG` (under
//! eight: a stick, by hand), each carrying its width; the mesher draws each
//! as a post and joins it to the pieces beside it (`mesh::branch_block`).
//!
//! The crown is clumps rather than one ball **because the branches are the
//! point**. The ordinary canopy is five rows of leaves round the top of the
//! trunk, and a trunk of posts inside it would be a tree nobody ever sees
//! the inside of. Clumps over the tips leave gaps a player looks through at
//! the limbs holding them up.
//!
//! ## A tree, not a lattice
//!
//! **No piece may touch wood other than the piece it grows from.** The
//! mesher joins every piece to every piece beside it -- it cannot know
//! which of two neighbours is the parent -- so a limb's upturned tip one
//! column from the trunk is joined to the trunk as well, and the tree grows
//! a closed square of bark in the air. `Grower::grow` refuses such a piece
//! and the limb stops short; `a_branch_tree_is_a_tree_and_not_a_lattice`
//! counts the joins.
//!
//! ## Chunk borders
//!
//! Everything here is decided from the root's hash, the column cache and
//! offsets from the root, never from what is already in the block array --
//! the contract `WorldGen::place_trees` describes. A branching tree reaches
//! `MAX_CANOPY_RADIUS` like the broadleaf it replaces, so the pass that
//! roots it needed no wider border; a sapling reaches one column.
//!
//! ## What was not done in this first version
//!
//! Firs, birches and acacias keep their log trunks; so do old trees and the
//! dead wood, whose snags have no crown for branches to hold. A tree felled
//! in one of these worlds comes down by `felling`'s support rule for
//! branches rather than by the trunk walk.

use std::collections::HashSet;

use super::{
    acacia_lean, hash2, put_block, Biome, Column, ColumnCache, WorldGen, MAX_CANOPY_RADIUS,
};
use crate::types::{
    block_kind, branch, in_bark_of, is_branch, is_leafy, BlockId, Chunk, BIRCH_WIDEST, BLOCK_ACACIA_LEAVES,
    BLOCK_AIR, BLOCK_BIRCH_LOG, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LOG, CHUNK_SIZE_X,
    CHUNK_SIZE_Y, CHUNK_SIZE_Z,
};

/// How many blocks of trunk a branching broadleaf carries over the biome's
/// own range.
///
/// **Taller, because a tree of posts is a tree you look up into.** The
/// first version grew the ordinary trunk, and an oak's four to six blocks
/// with the limbs off the top three of them put the crown at a player's
/// eyes: the branches the whole preset exists to show were behind the
/// leaves they held, and the player asked for the trees and the limbs on
/// them to be higher. Three more puts clear trunk between the ground and
/// the lowest limb. Not wider as well -- the crown's reach is the border
/// `place_trees` walks, see `a_branch_tree_stays_inside_the_border_the_tree_pass_walks`.
pub(super) const BRANCH_TALLER: i32 = 3;

/// How far a branching broadleaf reaches from its root, on either axis:
/// limbs three columns out and the leaves round their ends two more.
///
/// **Five, and it was three.** Three -- the ordinary canopy's radius -- left
/// a limb two columns long, which is a stub with a ball on it: there is no
/// room in two columns for a limb to rise, fork and thin, and a crown built
/// in that space is a cube of leaves with posts under it, which is what the
/// player called unrealistic. Five is as far as an old tree or an acacia
/// already reaches, so `place_trees` walks that border already and the
/// column cache is already sized for it (`super::FEATURE_MARGIN`); only the
/// broadleaf of a branch world is asked to use it.
pub const BRANCH_REACH: i32 = 5;
const _: () = assert!(BRANCH_REACH <= super::OLD_TREE_REACH);

/// How far out along its heading a limb's last piece reaches.
const LIMB_OUT: i32 = 3;

/// How near another tree's root can stand to a piece of a limb and the
/// piece still grow there, on either axis.
///
/// **One more than a limb reaches, which is the ladder.** The mesher joins
/// any two pieces that share a face, so two trees whose limbs pointed at
/// each other across a gap met in the middle and were drawn joined -- a bar
/// of bark hung between two crowns, the "ladders" the third set of pictures
/// found in a close wood. A piece that would stand within this of a
/// neighbour's root is not grown, and the limb stops short. Decided from
/// the root's hash rather than from the blocks either tree has written, so
/// both chunks of a seam decide it the same way.
const NEIGHBOUR_REACH: i32 = LIMB_OUT + 1;

/// A cell of a tree as an offset from the ground under its root --
/// `(0, 1, 0)` is the foot of the trunk -- and what stands in it.
pub type Cell = ((i32, i32, i32), BlockId);

/// The four ways a limb can reach, each a quarter turn anticlockwise from
/// the one before -- which is what makes `(-dz, dx)` the next one along.
const AROUND: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// How far outside the chunk a sapling may be rooted and still reach into
/// it: the stem, and a side shoot or a leaf one column off it.
const SAPLING_REACH: i32 = 1;

/// How many columns round a sapling must hold no grown tree's root.
///
/// **A sapling grows where the grown trees leave light**, and that is not
/// only a story: a limb reaches `LIMB_OUT` columns from its trunk, and a
/// stem one column from a limb's tip would be joined to it by the mesher --
/// a bar of bark from a young tree into an old one -- or one column more,
/// by a side shoot. Two past the limb is the nearest a root can stand with
/// no piece of its tree beside anything the sapling grows.
const SAPLING_CLEARANCE: i32 = LIMB_OUT + 2;

/// ...and round a grown birch: two past a birch's limb, which is one column
/// shorter than an oak's.
///
/// **Its own, because a birch wood had no saplings in it.** Asked with the
/// oak's five, a sapling needed an eleven-by-eleven square with no grown tree
/// in it, and a birch wood holds about four trees in that square: one sapling
/// in fifty was let stand, and eight chunks of birch wood came up with none.
/// A birch's limbs cannot reach a stem five columns off, so the oak's clearance
/// was refusing room a birch never takes.
const BIRCH_SAPLING_CLEARANCE: i32 = BIRCH_LIMB_OUT + 2;

/// ...and round another sapling: two, so neither's side shoot touches the
/// other's stem.
const SAPLING_SPACING_CLEARANCE: i32 = 2;

/// How wide the trunk is at `level` (1 is the piece on the ground) of a
/// trunk `height` tall, in sixteenths.
///
/// A straight taper from the foot to six at the top, so the top of every
/// trunk is a twig a player can reach and pull from. A foot of fourteen for
/// the tall ones (a maple's trunk is two longer than an oak's) and twelve
/// for the rest: a full sixteen reads as the log cube this replaces, which
/// is the thing a player is meant to notice is gone.
pub(super) fn trunk_width(level: i32, height: i32) -> u8 {
    const TOP: i32 = 6;
    let foot = if height >= 7 { 14 } else { 12 };
    let span = (height - 1).max(1);
    (foot - (foot - TOP) * (level - 1).clamp(0, span) / span) as u8
}

/// A tree's wood as it is grown: every piece remembers nothing but where
/// it is, and a new one is refused if it would touch any piece but its
/// parent. See the module note, "A tree, not a lattice".
#[derive(Default)]
struct Grower {
    wood: Vec<Cell>,
    taken: HashSet<(i32, i32, i32)>,
}

impl Grower {
    /// Thicken a living fork to carry its surviving tips. Count from the ends
    /// inwards, *after* the ground and neighbouring trees have clipped the
    /// limbs: a shoot that never grew cannot make its parent heavier. Keep
    /// the species' original taper as a floor and its foot as a ceiling.
    fn carry_the_crown(&mut self) {
        if !modern_limbs() || self.wood.is_empty() { return; }
        let max = crate::types::branch_width(self.wood[0].1).unwrap();
        let mut tips = std::collections::HashMap::<(i32,i32,i32),u16>::with_capacity(self.wood.len());
        for (at, id) in self.wood.iter_mut().rev() {
            let count = tips.remove(at).unwrap_or(1);
            let width = (4..=max).step_by(2)
                .find(|&w| u16::from(w).pow(2) >= 16 * count).unwrap_or(max);
            *id = branch(width.max(crate::types::branch_width(*id).unwrap()));
            // Every grown cell has precisely one earlier neighbour (grow's
            // tree invariant). Mark visited cells so a sibling cannot feed
            // the fork a second time from the other side.
            self.taken.remove(at);
            let (x,y,z) = *at;
            if let Some(parent) = [(x,y-1,z),(x,y+1,z),(x-1,y,z),(x+1,y,z),(x,y,z-1),(x,y,z+1)]
                .into_iter().find(|p| self.taken.contains(p)) {
                *tips.entry(parent).or_default() += count;
            }
        }
    }

    /// Adds a piece `width16` across at `at`, grown from `parent`. False,
    /// and nothing added, if the cell is taken or touches other wood.
    fn grow(&mut self, at: (i32, i32, i32), parent: Option<(i32, i32, i32)>, width16: u8) -> bool {
        if self.taken.contains(&at) {
            return false;
        }
        let (x, y, z) = at;
        let touches = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
            .iter()
            .map(|&(dx, dy, dz)| (x + dx, y + dy, z + dz))
            .any(|near| Some(near) != parent && self.taken.contains(&near));
        if touches {
            return false;
        }
        self.taken.insert(at);
        self.wood.push((at, branch(width16)));
        true
    }
}

thread_local! {
    static MODERN_LIMBS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// **Whether the masses are torn the way they were before they held on
    /// to their wood** (`blob`), and a fork with no arms stops bare
    /// (`branch_tree_cells`). Set for the length of a chunk by
    /// [`OldCrowns`], for a world drawn at a scale older than the landforms.
    ///
    /// **An old world's new chunks are the old generator's to the block**
    /// (`landforms_tests::an_old_worlds_new_chunks_are_the_old_generators_to_the_block`):
    /// a crown that straddles the edge of the explored country would
    /// otherwise be half one tree and half another, with the old half's loose
    /// leaves beside the new half's whole mass. A flag for the chunk rather
    /// than an argument down every builder, because the builders are called
    /// from a dozen places and only the generator knows its scale; the server
    /// growing a sapling asks the builders with it clear, which is the crown
    /// as it is drawn now.
    static TORN_CROWNS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Holds [`TORN_CROWNS`] for as long as it lives, and puts back what was
/// there, so a thread that drew an old world's chunk and then grows a
/// sapling does not grow it torn.
pub(super) struct OldCrowns(bool, bool);

impl OldCrowns {
    pub(super) fn when(old: bool, modern: bool) -> OldCrowns {
        OldCrowns(TORN_CROWNS.with(|torn| torn.replace(old)), MODERN_LIMBS.with(|m| m.replace(modern)))
    }
}

impl Drop for OldCrowns {
    fn drop(&mut self) {
        TORN_CROWNS.with(|torn| torn.set(self.0));
        MODERN_LIMBS.with(|m| m.set(self.1));
    }
}

fn torn_crowns() -> bool {
    TORN_CROWNS.with(std::cell::Cell::get)
}

fn modern_limbs() -> bool {
    MODERN_LIMBS.with(std::cell::Cell::get) && !torn_crowns()
}

/// A mass of leaves round `centre`: an ellipsoid `across` wide each way from
/// the middle and `up` high, with a ragged skin and a few holes in it.
///
/// **An ellipsoid with the rim torn, not a rounded square.** The clumps of
/// the first version were a square slab of three rows with the corners off,
/// and a crown of them read as cubes of leaves parked on the ends of posts.
/// Leaves in a real crown gather into flattened masses round the ends of the
/// limbs -- wider than they are tall -- with daylight through the edge and a
/// gap here and there inside. One in three of the outer half goes missing and
/// one in eleven of the inner, hashed from the offset and `salt` so both
/// chunks a mass straddles leave out the same leaves.
///
/// **The tearing never lets go of the wood.** "у деревьев проблема с
/// креплением листвы на ветки": the rolls were made leaf by leaf with no
/// regard for what held what, and a mass is centred on the wood it hangs
/// from -- a limb's tip, a leader, the cell under a birch's tip. So the six
/// leaves round the middle could all go, and the tip stood bare with its
/// leaves a cell off in the air; and an outer leaf whose inner neighbours
/// had gone was a leaf by itself, joined to nothing, hanging beside the
/// crown (`tree_tests::every_leaf_of_a_generated_tree_holds_on_to_its_wood`
/// counted one in every two or three trees). The middle and the six round it
/// are kept now, and a leaf is kept only if it is joined through faces to the
/// middle by leaves that are kept: the holes a crown shows are the same kind
/// of hole, and none of them is a leaf cut loose.
fn blob(out: &mut Vec<Cell>, centre: (i32, i32, i32), across: i32, up: i32, salt: u32, leaves: BlockId) {
    hung_blob(out, centre, (0, 0, 0), across, up, salt, leaves);
}

/// [`blob`], held by the wood at `anchor` (an offset from the middle) rather
/// than at the middle: a birch's masses hang *under* the tip that holds them,
/// and with the middle kept and the tip one over it the tip still stood bare
/// whenever its four sides and its top were torn away.
fn hung_blob(
    out: &mut Vec<Cell>,
    (cx, cy, cz): (i32, i32, i32),
    anchor: (i32, i32, i32),
    across: i32,
    up: i32,
    salt: u32,
    leaves: BlockId,
) {
    let (a, u) = (across.max(1), up.max(1));
    let limit = a * a * u * u;
    let torn = torn_crowns();
    let mut kept: HashSet<(i32, i32, i32)> = HashSet::new();
    for dy in -u..=u {
        for dz in -a..=a {
            for dx in -a..=a {
                let reach = (dx * dx + dz * dz) * u * u + dy * dy * a * a;
                // `+ a * u` rounds the surface out, as the acacia's plate
                // does: without it every mass has a single leaf standing
                // proud at each compass point.
                if reach > limit + a * u {
                    continue;
                }
                let roll = hash2(dx * 7 + dy * 31, dz * 13 - dy * 3, salt);
                let outer = reach * 2 > limit;
                let holds = !torn
                    && (dx - anchor.0).abs() + (dy - anchor.1).abs() + (dz - anchor.2).abs() <= 1;
                if !holds && ((outer && roll.is_multiple_of(3)) || (!outer && roll.is_multiple_of(11))) {
                    continue;
                }
                kept.insert((dx, dy, dz));
            }
        }
    }
    // What is joined to the middle, walked out from it through faces --
    // in the order the rolls were made, so the cells come out as they did.
    let mut joined = HashSet::from([(0, 0, 0), anchor]);
    let mut stack = vec![(0, 0, 0), anchor];
    while let Some((x, y, z)) = stack.pop() {
        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            let n = (x + dx, y + dy, z + dz);
            if kept.contains(&n) && joined.insert(n) {
                stack.push(n);
            }
        }
    }
    for dy in -u..=u {
        for dz in -a..=a {
            for dx in -a..=a {
                if joined.contains(&(dx, dy, dz)) || (torn && kept.contains(&(dx, dy, dz))) {
                    out.push(((cx + dx, cy + dy, cz + dz), leaves));
                }
            }
        }
    }
}

/// Every cell of a branching tree, leaves first and wood after -- the order
/// they are written in, so a piece of wood replaces a leaf a clump put in
/// its way, the rule `place_tree` keeps.
///
/// ## The shape
///
/// * **A trunk** tapering from twelve or fourteen sixteenths to six, and on
///   one tree in three **forked** three below its top: two leaders stepping
///   out a column either side and up, each with its own crown.
/// * **Four to seven limbs** in a spiral a quarter turn apart, spread over
///   the trunk from under half way up to the fork or the top -- not a whorl
///   off the last three blocks. Each goes out two columns, rises one, goes
///   on a third column (straight on, or turning aside), and rises to a tip:
///   a staircase, which is the nearest a grid of posts comes to a limb
///   growing out *and up*. It thins as it goes, and a side shoot leaves it
///   near the trunk with a small mass of its own.
/// * **Leaves in masses** (`blob`): a flattened one round every tip and a
///   deeper one over each leader, overlapping into a crown with gaps in it.
///
/// Stays inside `BRANCH_REACH` of the root on both axes: a limb's tip is
/// `LIMB_OUT` columns out and its mass two more. See
/// `a_branch_tree_stays_inside_the_border_the_tree_pass_walks`.
///
/// `rise(dx, dz)` is how far the ground under a column stands above the
/// ground under the root. **A limb only grows where there is air under
/// it.** The first pictures of a wood on rolling ground had limbs lying on
/// the grass of the rise beside their tree -- joined to that grass by the
/// mesher as though it were a foot -- and, where the rise was higher, a
/// limb written straight into the hillside, because wood overwrites what
/// it lands in. Asked of the column cache, which both chunks of a border
/// hold the same copy of; see `Grower` for why the limb then stops short
/// rather than bending round.
///
/// `neighbour(dx, dz)` is whether another grown tree is rooted at that
/// offset; see `NEIGHBOUR_REACH`.
pub(super) fn branch_tree_cells(
    height: i32,
    canopy: i32,
    variant: u32,
    leaves: BlockId,
    rise: impl Fn(i32, i32) -> i32,
    neighbour: impl Fn(i32, i32) -> bool,
) -> Vec<Cell> {
    let height = height + BRANCH_TALLER;
    let mut crown: Vec<Cell> = Vec::new();
    let mut tree = Grower::default();
    let over_air = |(dx, dy, dz): (i32, i32, i32)| dy >= rise(dx, dz) + 2;
    let crowded = |(x, _, z): (i32, i32, i32)| {
        (-NEIGHBOUR_REACH..=NEIGHBOUR_REACH).any(|oz| {
            (-NEIGHBOUR_REACH..=NEIGHBOUR_REACH)
                .any(|ox| (x + ox, z + oz) != (0, 0) && neighbour(x + ox, z + oz))
        })
    };

    // Everything off the trunk has to have air under it and room from the
    // trees round it; the trunk itself stands on the root's own ground.
    let may_grow = |at: (i32, i32, i32)| over_air(at) && !crowded(at);

    // The trunk, to the fork or to the top.
    let fork = (variant.is_multiple_of(3) && height >= 8).then_some(height - 3);
    let trunk_top = fork.unwrap_or(height);
    for level in 1..=trunk_top {
        let parent = (level > 1).then_some((0, level - 1, 0));
        tree.grow((0, level, 0), parent, trunk_width(level, height));
    }
    // The leaders: one twig on up out of the top, or two out of the fork.
    let mut leaders: Vec<(i32, i32, i32)> = Vec::new();
    match fork {
        None => {
            if tree.grow((0, height + 1, 0), Some((0, height, 0)), 4) {
                leaders.push((0, height + 1, 0));
            }
        }
        Some(at) => {
            let (ax, az) = AROUND[(variant >> 11) as usize % 4];
            for (lx, lz) in [(ax, az), (-ax, -az)] {
                let side = (lx, at, lz);
                if !may_grow(side) || !tree.grow(side, Some((0, at, 0)), trunk_width(at + 1, height)) {
                    continue;
                }
                let mut last = side;
                for level in at + 1..=height + 1 {
                    let up = (lx, level, lz);
                    let width = if level > height { 4 } else { trunk_width(level, height) };
                    if !tree.grow(up, Some(last), width) {
                        break;
                    }
                    last = up;
                }
                leaders.push(last);
            }
            // **A fork with neither arm is a stem that goes on.** In a close
            // wood both arms can be refused (`NEIGHBOUR_REACH`), and the
            // trunk stopped at the fork with no leader and no mass over it:
            // a bare pole three blocks under the crown it should have held,
            // the tip of the tree ending in air. It grows on as an unforked
            // trunk does, to its top and a leader out of it.
            if leaders.is_empty() && !torn_crowns() {
                let mut last = (0, at, 0);
                for level in at + 1..=height + 1 {
                    let up = (0, level, 0);
                    let width = if level > height { 4 } else { trunk_width(level, height) };
                    if !tree.grow(up, Some(last), width) {
                        break;
                    }
                    last = up;
                }
                leaders.push(last);
            }
        }
    }
    // A deep mass over each leader: the biome's canopy says how wide.
    let across = if canopy >= MAX_CANOPY_RADIUS { 3 } else { 2 };
    for (n, &(lx, ly, lz)) in leaders.iter().enumerate() {
        blob(&mut crown, (lx, ly, lz), across, 2, variant ^ (0x51 * (n as u32 + 1)), leaves);
    }

    // The limbs, in a spiral up the trunk.
    let limbs = 4 + ((variant >> 3) & 3) as usize;
    let first = (variant >> 5) as usize;
    // Nine twentieths up, rounded up: rounded down, an eight-block trunk
    // put its lowest limb at three, under two fifths of the stem.
    let lowest = ((height * 9 + 19) / 20).max(3);
    let highest = (trunk_top - 1).max(lowest);
    for i in 0..limbs {
        let (dx, dz) = AROUND[(first + i) % 4];
        // Which way a limb turns aside, and a side shoot the other way.
        let turn = if (variant >> (8 + i)) & 1 == 1 { 1 } else { -1 };
        let (px, pz) = (-dz * turn, dx * turn);
        let level = lowest + (i as i32 * (highest - lowest + 1)) / limbs as i32;
        // Four narrower than the trunk it leaves, and between four and
        // eight: a limb out of a twelve-wide foot is a bough you need an axe
        // for, one out of the thin top is a twig.
        let out = (trunk_width(level, height) as i32 - 4).clamp(4, 8) as u8;
        let middle = (out - 2).max(4);
        // **Never thinner than four sixteenths.** Two was the tip the first
        // versions ended on, and from twenty blocks a two-sixteenths post is
        // under a pixel: the leaves on it hung in the air.
        let tip_width = 4;
        // Hashed rather than read off a bit: the variant's low bits are
        // already spent on the count, the spiral and the turns, and a bit
        // past the thirteenth is one no small variant has -- which is how
        // the border test found every limb in its sample turning aside.
        let straight_on = hash2(i as i32, 0, variant ^ 0x57A1).is_multiple_of(2);
        // Some limbs sweep sideways before rising, instead of every crown
        // being carried on the same right-angled bracket.
        let sweep = modern_limbs() && !straight_on && hash2(i as i32, 1, variant).is_multiple_of(2);
        let (mx,mz) = if sweep {(dx+px,dz+pz)} else {(2*dx,2*dz)};
        let third = if straight_on { (LIMB_OUT * dx, level + 1, LIMB_OUT * dz) } else { (2 * dx + px, level + 1, 2 * dz + pz) };
        let path = [
            ((dx, level, dz), out),
            ((mx, level, mz), middle),
            ((mx, level + 1, mz), middle),
            (third, tip_width),
            ((third.0, level + 2, third.2), tip_width),
        ];
        let mut last = (0, level, 0);
        for &(at, width) in &path {
            if !may_grow(at) || !tree.grow(at, Some(last), width) {
                break;
            }
            last = at;
        }
        if last.0 == 0 && last.2 == 0 {
            continue;
        }
        blob(&mut crown, last, 2, 1, variant ^ (0x9E37 * (i as u32 + 1)), leaves);
        // A side shoot off the first piece, the other way from the turn:
        // one out and one up, never beside the trunk or the limb it leaves.
        let base = (dx, level, dz);
        if last != base && tree.taken.contains(&base) {
            let shoot = (dx - px, level, dz - pz);
            let rise = (shoot.0, level + 1, shoot.2);
            if may_grow(shoot) && tree.grow(shoot, Some(base), tip_width) {
                let end = if may_grow(rise) && tree.grow(rise, Some(shoot), tip_width) { rise } else { shoot };
                blob(&mut crown, end, 1, 1, variant ^ (0x7C1 * (i as u32 + 1)), leaves);
            }
        }
    }
    tree.carry_the_crown();
    crown.extend(tree.wood);
    crown
}

/// How many blocks of trunk a birch of pieces carries over the birch wood's
/// own range (`Biome::tree_shape`).
///
/// **Two, where an oak takes `BRANCH_TALLER`'s three.** A birch is already the
/// tallest broadleaf in the world and a mast is what it is; what the pieces
/// buy it is limbs, and limbs start two fifths up a stem, so two more blocks
/// keep its lowest leaves clear of a walking player's head.
pub(super) const BIRCH_TALLER: i32 = 2;

/// How far a birch of pieces reaches from its root, on either axis: a limb
/// `BIRCH_LIMB_OUT` columns out and the leaves hanging one past it.
///
/// **Inside the birch's own border and not the oak's**: `place_trees` walks
/// `MAX_CANOPY_RADIUS` round a birch root, and a birch that spread like an oak
/// would be an oak in white bark -- the confusion `place_birch` was written
/// to avoid.
pub const BIRCH_REACH: i32 = 3;
const _: () = assert!(BIRCH_REACH <= super::MAX_CANOPY_RADIUS);

/// How far out a birch's limb goes before it turns up.
const BIRCH_LIMB_OUT: i32 = 2;

/// How wide a birch's trunk is at `level` of a trunk `height` tall: twelve
/// at the foot, which is `GROWN_FOOT` and the widest a birch's bark comes in
/// (`BIRCH_WIDEST`), down to four at the top.
fn birch_trunk_width(level: i32, height: i32) -> u8 {
    let foot = BIRCH_WIDEST as i32;
    let span = (height - 1).max(1);
    (foot - (foot - 4) * (level - 1).clamp(0, span) / span) as u8
}

/// Every cell of a birch built of pieces, leaves first and wood after --
/// in the oak's bark, which `in_bark` turns white.
///
/// ## The shape
///
/// * **A slender stem**, twelve sixteenths at the foot to a four-wide leader
///   out of the top, with a narrow deep mass of leaves round its tip.
/// * **Five to eight short limbs** in a spiral from two fifths of the way up
///   to two under the top: one column out, one more, and up -- a birch's
///   branches rise from the stem rather than spreading from it.
/// * **Leaves hanging off each end**, a mass one across and two deep centred
///   under the tip: the weeping twigs a birch is recognised by, drawn in the
///   only way a grid of cells has of drooping.
///
/// Rejected: *`branch_tree_cells` with a narrower crown.* An oak's limbs go
/// out three columns and fork; cut to a birch's reach they are stubs with
/// balls on, which is the cube-on-a-post the oak's own reach was widened to
/// get rid of. A birch is a different silhouette -- a mast with its bark
/// showing between small hanging masses -- and the shape has to be its own.
///
/// `rise` and `neighbour` as for `branch_tree_cells`: a limb only over air,
/// and never within a limb's reach of another tree's root.
pub(super) fn birch_tree_cells(
    height: i32,
    variant: u32,
    leaves: BlockId,
    rise: impl Fn(i32, i32) -> i32,
    neighbour: impl Fn(i32, i32) -> bool,
) -> Vec<Cell> {
    let height = height + BIRCH_TALLER;
    let mut crown: Vec<Cell> = Vec::new();
    let mut tree = Grower::default();
    let over_air = |(dx, dy, dz): (i32, i32, i32)| dy >= rise(dx, dz) + 2;
    // One past a limb, for `NEIGHBOUR_REACH`'s reason: two birches whose limbs
    // pointed at each other would meet in a bar of bark.
    let near = BIRCH_LIMB_OUT + 1;
    let crowded = |(x, _, z): (i32, i32, i32)| {
        (-near..=near).any(|oz| (-near..=near).any(|ox| (x + ox, z + oz) != (0, 0) && neighbour(x + ox, z + oz)))
    };
    let may_grow = |at: (i32, i32, i32)| over_air(at) && !crowded(at);

    for level in 1..=height {
        let parent = (level > 1).then_some((0, level - 1, 0));
        tree.grow((0, level, 0), parent, birch_trunk_width(level, height));
    }
    tree.grow((0, height + 1, 0), Some((0, height, 0)), 4);
    hung_blob(&mut crown, (0, height, 0), (0, 1, 0), 1, 2, variant ^ 0xB1C4, leaves);

    let limbs = 5 + ((variant >> 3) & 3) as usize;
    let first = (variant >> 5) as usize;
    // Five at the lowest: the mass under a limb's tip hangs two cells, and a
    // limb at five leaves it at three, over a standing player's head.
    let lowest = ((height * 2 + 4) / 5).max(5);
    let highest = (height - 2).max(lowest);
    for i in 0..limbs {
        let (dx, dz) = AROUND[(first + i) % 4];
        let level = lowest + (i as i32 * (highest - lowest + 1)) / limbs as i32;
        let out = (birch_trunk_width(level, height) as i32 - 4).clamp(4, 6) as u8;
        let turn = hash2(i as i32, 2, variant);
        let bend = if modern_limbs() && turn.is_multiple_of(3) { if turn & 1 == 0 { 1 } else { -1 } } else { 0 };
        let (end_x,end_z) = if bend == 0 { (BIRCH_LIMB_OUT*dx,BIRCH_LIMB_OUT*dz) } else { (dx-dz*bend,dz+dx*bend) };
        let path = [
            ((dx, level, dz), out),
            ((end_x, level, end_z), 4),
            ((end_x, level + 1, end_z), 4),
        ];
        let mut last = (0, level, 0);
        for &(at, width) in &path {
            if !may_grow(at) || !tree.grow(at, Some(last), width) {
                break;
            }
            last = at;
        }
        if (last.0, last.2) == (0, 0) {
            continue;
        }
        hung_blob(&mut crown, (last.0, last.1 - 1, last.2), (0, 1, 0), 1, 2, variant ^ (0xB12C * (i as u32 + 1)), leaves);
    }
    tree.carry_the_crown();
    crown.extend(tree.wood);
    crown
}

/// The timber a tree in these leaves is: a birch's for birch leaves, an oak's
/// for every other leaf -- the apple, the maple, the acacia and the oak are
/// all an oak's timber (`Biome::tree_wood`).
///
/// **The leaf decides, because the leaf is what the server can see.** A young
/// tree is grown from nothing but the blocks round its root
/// (`tree_stage_cells`), and the one thing that says which wood it is, before
/// its stem is anything but twigs, is the tuft on top.
pub fn bark_for(leaves: BlockId) -> BlockId {
    // ...and a prickly pear's pads are on cactus wood (`opuntia`, "the tree").
    if block_kind(leaves) == crate::types::BLOCK_CACTUS {
        return crate::types::BLOCK_CACTUS_LOG;
    }
    // ...and a desert poplar's crown is on the willow's: one family, one
    // timber (`types::BLOCK_POPLAR_LEAVES`).
    if block_kind(leaves) == crate::types::BLOCK_POPLAR_LEAVES {
        return crate::types::BLOCK_WILLOW_LOG;
    }
    // A wood's own crown says its wood (`wood::WOODS`) -- a birch's, a
    // willow's; every other leaf is on an oak's timber.
    crate::wood::WOODS.iter().find(|w| w.leaves == block_kind(leaves)).map_or(BLOCK_LOG, |w| w.log)
}

/// A tree's cells with every piece in the bark of `log`. See
/// `types::in_bark_of`.
pub(super) fn in_bark(cells: Vec<Cell>, log: BlockId) -> Vec<Cell> {
    if block_kind(log) == BLOCK_LOG {
        return cells;
    }
    cells.into_iter().map(|(at, id)| (at, in_bark_of(id, log))).collect()
}

/// Writes a birch built of pieces into a chunk. See `birch_tree_cells`.
#[allow(clippy::too_many_arguments)] // a shape, a place, its ground and its wood
pub(super) fn place_birch_tree(
    blocks: &mut [BlockId],
    columns: &ColumnCache,
    lx: i32,
    ground: i32,
    lz: i32,
    height: i32,
    variant: u32,
    (log, leaves): (BlockId, BlockId),
    neighbour: impl Fn(i32, i32) -> bool,
) {
    // The leader and the mass round it reach three over the trunk.
    if ground + height + BIRCH_TALLER + 3 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let rise = |dx: i32, dz: i32| columns.at(lx + dx, lz + dz).height - ground;
    for ((dx, dy, dz), id) in in_bark(birch_tree_cells(height, variant, leaves, rise, neighbour), log) {
        put_block(blocks, lx + dx, ground + dy, lz + dz, id, is_branch(id));
    }
}

/// Every cell of a sapling, leaves first and wood after.
///
/// **Two to four twigs of stem and a tuft of leaves on the end.** Thin
/// enough everywhere to take by hand -- six sixteenths at the foot of the
/// tallest -- which is the whole reason a sapling is in the world: sticks
/// in the first minute, from something that grows in the wood, before
/// there is an axe to take a limb.
///
/// Reaches one column from its root: a side shoot on the taller ones and
/// the leaves round the top. See `SAPLING_REACH`. The side shoot keeps air
/// under it, for the limb's reason -- see `branch_tree_cells`.
pub(super) fn sapling_cells(variant: u32, leaves: BlockId, rise: impl Fn(i32, i32) -> i32) -> Vec<Cell> {
    const STEMS: [&[u8]; 3] = [&[4, 2], &[4, 4, 2], &[6, 4, 4, 2]];
    let stem = STEMS[(variant % 3) as usize];
    let height = stem.len() as i32;
    let mut crown: Vec<Cell> = Vec::new();
    let mut tree = Grower::default();
    for (i, &width) in stem.iter().enumerate() {
        let level = i as i32 + 1;
        tree.grow((0, level, 0), (level > 1).then_some((0, level - 1, 0)), width);
    }
    // A leaf over the top, and the ring round the last twig with one in
    // three gone -- ragged, and never so full it reads as a bush.
    crown.push(((0, height + 1, 0), leaves));
    for (n, &(dx, dz)) in AROUND.iter().enumerate() {
        if hash2(n as i32, height, variant ^ 0x5A91).is_multiple_of(3) {
            continue;
        }
        crown.push(((dx, height, dz), leaves));
    }
    // A side shoot on half of the taller ones, with a leaf beside its end.
    if height >= 3 && (variant >> 4) & 1 == 1 {
        let (dx, dz) = AROUND[(variant >> 6) as usize % 4];
        let level = height - 1;
        if level >= rise(dx, dz) + 2 && tree.grow((dx, level, dz), Some((0, level, 0)), 2) {
            crown.push(((dx - dz, level, dz + dx), leaves));
        }
    }
    crown.extend(tree.wood);
    crown
}

/// How wide a tree's foot is once it has finished growing, in sixteenths.
///
/// **The one thing that tells a young tree from a grown one on the blocks
/// alone.** Every grown tree this generator plants stands on a foot of
/// twelve or more (`trunk_width`, the acacia's and the baobab's too), and
/// every stage of a young one on less -- so the server can ask a root "are
/// you still growing" without a record of which trees the world planted
/// grown, and a grown tree is never rebuilt into something else under a
/// player who has been cutting its limbs.
pub const GROWN_FOOT: u8 = 12;

/// How many shapes a young tree takes, the last of them a grown tree: a
/// sapling, two young trees, and the tree.
pub const TREE_STAGES: u8 = 4;

/// Which young tree grows at a column, whatever world it is in.
///
/// **Not seeded**, where every other roll in the generator is. The server
/// grows a sapling by working out the shape it has and the shape it gets,
/// and it does that with nothing but the root's position -- the growth
/// mechanic is handed a world of blocks, not the generator. A sapling the
/// generator put down from a seeded hash would be a shape the server could
/// not reproduce, and it would never grow.
pub fn young_tree_variant(gx: i32, gz: i32) -> u32 {
    hash2(gx, gz, 0x5A_911A)
}

/// Every cell of a young tree at `stage`, leaves first and wood after, as
/// offsets from the ground under its root; `None` past the last stage.
///
/// * **0**, the sapling the generator plants (`sapling_cells`).
/// * **1**, five blocks of stem six sixteenths at the foot -- still taken by
///   hand -- with two or three short limbs and a mass of leaves.
/// * **2**, seven blocks on a foot of ten, an axe's work now, the same limbs
///   on a taller stem.
/// * **3**, the grown branching tree (`branch_tree_cells`), on a foot of
///   `GROWN_FOOT` or more, after which nothing grows -- or, in birch leaves,
///   the grown birch (`birch_tree_cells`), on a foot of exactly that.
///
/// **In the bark the leaves say** (`bark_for`): a birch sapling is twigs of
/// birch and grows into a birch. The first three stages are the same shape
/// in either wood, so the server can tell a young birch's stage by the stem
/// alone exactly as it tells an oak's.
///
/// `rise` as for every tree here: a limb only grows over air.
pub fn tree_stage_cells(
    stage: u8,
    variant: u32,
    leaves: BlockId,
    rise: impl Fn(i32, i32) -> i32,
) -> Option<Vec<Cell>> {
    // **A prickly pear grows by its own shapes** (`opuntia::tree_cells`):
    // a crown of pads is what tells it, as a crown of leaves tells every
    // other tree, and its shapes are already in its own bark.
    // The giant past the last stage is the generator's alone.
    if block_kind(leaves) == crate::types::BLOCK_CACTUS {
        return (stage < TREE_STAGES).then(|| crate::opuntia::tree_cells(stage, variant, rise)).flatten();
    }
    let log = bark_for(leaves);
    let cells = match stage {
        0 => sapling_cells(variant, leaves, rise),
        1 => young_cells(5, 6, variant, leaves, rise),
        2 => young_cells(7, 10, variant, leaves, rise),
        3 if log == BLOCK_BIRCH_LOG => birch_tree_cells(6 + (variant % 5) as i32, variant, leaves, rise, |_, _| false),
        3 => branch_tree_cells(4 + (variant % 3) as i32, 2, variant, leaves, rise, |_, _| false),
        _ => return None,
    };
    Some(in_bark(cells, log))
}

/// How many pieces of wood stand in a straight column up from the root, and
/// how wide the foot is: the two numbers a stage is told apart by, measured
/// the way the server measures a tree standing in the world.
pub fn stem_of(cells: &[Cell]) -> (i32, u8) {
    let wood: HashSet<(i32, i32, i32)> =
        cells.iter().filter(|(_, id)| is_branch(*id)).map(|&(at, _)| at).collect();
    let length = (1..).take_while(|&y| wood.contains(&(0, y, 0))).count() as i32;
    let foot = cells
        .iter()
        .rev()
        .find(|(at, id)| *at == (0, 1, 0) && is_branch(*id))
        .and_then(|&(_, id)| crate::types::branch_width(id))
        .unwrap_or(0);
    (length, foot)
}

/// A young tree: a stem `height` tall tapering from `foot` to four, two or
/// three limbs two columns long off its upper half, and small masses of
/// leaves over the stem and the limbs. See `tree_stage_cells`.
fn young_cells(height: i32, foot: u8, variant: u32, leaves: BlockId, rise: impl Fn(i32, i32) -> i32) -> Vec<Cell> {
    let mut crown: Vec<Cell> = Vec::new();
    let mut tree = Grower::default();
    let over_air = |(dx, dy, dz): (i32, i32, i32)| dy >= rise(dx, dz) + 2;
    for level in 1..=height {
        let width = foot as i32 - (foot as i32 - 4) * (level - 1) / (height - 1).max(1);
        tree.grow((0, level, 0), (level > 1).then_some((0, level - 1, 0)), width as u8);
    }
    blob(&mut crown, (0, height, 0), 2, 1, variant, leaves);
    let limbs = 2 + ((variant >> 3) & 1) as usize;
    let first = (variant >> 5) as usize;
    for i in 0..limbs {
        let (dx, dz) = AROUND[(first + i) % 4];
        let level = (height - 1 - i as i32).max(2);
        let mut last = (0, level, 0);
        for at in [(dx, level, dz), (2 * dx, level, 2 * dz), (2 * dx, level + 1, 2 * dz)] {
            if !over_air(at) || !tree.grow(at, Some(last), 4) {
                break;
            }
            last = at;
        }
        if (last.0, last.2) != (0, 0) {
            blob(&mut crown, last, 1, 1, variant ^ (0x9E37 * (i as u32 + 1)), leaves);
        }
    }
    crown.extend(tree.wood);
    crown
}

/// Writes a branching tree into a chunk's block array. `lx`/`lz` may be
/// outside the chunk, as for every tree: see `place_tree`.
#[allow(clippy::too_many_arguments)] // a shape, a place, its ground and a material
pub(super) fn place_branch_tree(
    blocks: &mut [BlockId],
    columns: &ColumnCache,
    lx: i32,
    ground: i32,
    lz: i32,
    height: i32,
    canopy: i32,
    variant: u32,
    leaves: BlockId,
    neighbour: impl Fn(i32, i32) -> bool,
) {
    // The leader and the crown clump over it reach three above the trunk.
    if ground + height + BRANCH_TALLER + 3 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let rise = |dx: i32, dz: i32| columns.at(lx + dx, lz + dz).height - ground;
    // In the bark of the wood whose crown it wears: a willow's limbs are
    // willow (`bark_for`), an oak's are left as they were built.
    let cells = in_bark(branch_tree_cells(height, canopy, variant, leaves, rise, neighbour), bark_for(leaves));
    for ((dx, dy, dz), id) in cells {
        // Wood overwrites and leaves fill air, as in `place_tree`.
        put_block(blocks, lx + dx, ground + dy, lz + dz, id, is_branch(id));
    }
}

/// A flat plate of acacia leaves round `(cx, cy, cz)`, one deep at the rim
/// and two over the middle, with a ragged edge -- `place_acacia`'s plate,
/// written as cells. See it for the circle and the rim.
fn plate(out: &mut Vec<Cell>, (cx, cy, cz): (i32, i32, i32), radius: i32, salt: u32) {
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            let d = dx * dx + dz * dz;
            if d > radius * radius + 1 {
                continue;
            }
            let rim = d > (radius - 1) * (radius - 1) + 1;
            if rim && hash2(dx, dz, salt).is_multiple_of(3) {
                continue;
            }
            out.push(((cx + dx, cy, cz + dz), BLOCK_ACACIA_LEAVES));
            if radius >= 3 && d <= (radius - 2) * (radius - 2) + 1 {
                out.push(((cx + dx, cy + 1, cz + dz), BLOCK_ACACIA_LEAVES));
            }
        }
    }
}

/// Every cell of an acacia built of branches, leaves first and wood after.
///
/// **The same tree `place_acacia` draws in logs, and the bend is where it
/// has to differ.** The log acacia steps across a corner, which joins two
/// cubes at an edge; a post joins only through a face, so a corner step
/// would leave the upper stem hanging beside the lower one with nothing
/// between them. The crook is walked instead -- out along one axis, up,
/// out along the other, and up to the plate -- which is a zig-zag a player
/// reads as a bent stem, and every piece of it thinner than the one below.
///
/// Forked trees split at the bend: the long limb takes the plate, and a
/// short one goes the other way, two columns out, with a small plate a
/// block lower -- the notched crown `place_acacia` draws.
///
/// Inside `super::ACACIA_REACH` on both axes: the long limb ends one column
/// out and its plate is four wide; the short limb ends two out and its
/// plate two. `a_branch_acacia_is_a_crooked_stem_of_pieces_under_a_plate_inside_its_reach`.
pub(super) fn acacia_branch_cells(
    trunk: i32,
    canopy: i32,
    variant: u32,
    rise: impl Fn(i32, i32) -> i32,
) -> Vec<Cell> {
    let mut crown: Vec<Cell> = Vec::new();
    let mut tree = Grower::default();
    let over_air = |(dx, dy, dz): (i32, i32, i32)| dy >= rise(dx, dz) + 2;
    let (sx, sz) = acacia_lean(variant);
    let forked = (variant >> 7) & 1 == 1;
    // Two or three up to the bend, as the log tree, and never lower: a
    // piece off the stem needs a block of air under it.
    let bend = 2 + ((variant >> 12) & 1) as i32;
    let top = trunk.max(bend + 2);
    let canopy = canopy.clamp(1, super::ACACIA_REACH - 1);

    for level in 1..=bend {
        let parent = (level > 1).then_some((0, level - 1, 0));
        let width = 12 - 4 * (level - 1) / (bend - 1).max(1);
        tree.grow((0, level, 0), parent, width as u8);
    }

    // The crook, then straight up to the top from wherever it got to.
    let mut last = (0, bend, 0);
    for (at, width) in [((sx, bend, 0), 8), ((sx, bend + 1, 0), 8), ((sx, bend + 1, sz), 6)] {
        if !over_air(at) || !tree.grow(at, Some(last), width) {
            break;
        }
        last = at;
    }
    for level in last.1 + 1..=top {
        let at = (last.0, level, last.2);
        let width = if level == top { 4 } else { 6 };
        if !tree.grow(at, Some(last), width.min(branch_width_of(&tree, last))) {
            break;
        }
        last = at;
    }
    plate(&mut crown, (last.0, last.1 + 1, last.2), canopy, variant);

    if forked {
        let short_top = (top - 1).max(bend + 2);
        let mut limb = (0, bend, 0);
        for (at, width) in [((-sx, bend, 0), 6), ((-sx, bend + 1, 0), 6), ((-2 * sx, bend + 1, 0), 4)] {
            if !over_air(at) || !tree.grow(at, Some(limb), width) {
                break;
            }
            limb = at;
        }
        if limb.0 == -2 * sx {
            for level in limb.1 + 1..=short_top {
                let at = (limb.0, level, limb.2);
                if !tree.grow(at, Some(limb), 4) {
                    break;
                }
                limb = at;
            }
            plate(&mut crown, (limb.0, limb.1 + 1, limb.2), (canopy - 2).max(1), variant ^ 0x5A11);
        }
    }
    crown.extend(tree.wood);
    crown
}

/// The width of a piece a `Grower` has already placed.
fn branch_width_of(tree: &Grower, at: (i32, i32, i32)) -> u8 {
    tree.wood
        .iter()
        .find(|(cell, _)| *cell == at)
        .and_then(|&(_, id)| crate::types::branch_width(id))
        .unwrap_or(16)
}

/// Writes a branching acacia into a chunk. See `acacia_branch_cells`.
#[allow(clippy::too_many_arguments)] // a shape, a place and its ground
pub(super) fn place_branch_acacia(
    blocks: &mut [BlockId],
    columns: &ColumnCache,
    lx: i32,
    ground: i32,
    lz: i32,
    trunk: i32,
    canopy: i32,
    variant: u32,
) {
    if ground + trunk.max(5) + 3 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let rise = |dx: i32, dz: i32| columns.at(lx + dx, lz + dz).height - ground;
    for ((dx, dy, dz), id) in acacia_branch_cells(trunk, canopy, variant, rise) {
        put_block(blocks, lx + dx, ground + dy, lz + dz, id, is_branch(id));
    }
}

/// How tall a baobab's bole is, for this variant: seven to nine, as the
/// log baobab.
fn baobab_height(variant: u32) -> i32 {
    7 + (variant % 3) as i32
}

/// Every cell of a baobab built of branches, leaves first and wood after.
///
/// **The bole is the widest piece there is, side by side**, which the
/// mesher joins into solid bark -- a baobab is all trunk, and a bottle of
/// posts with daylight between them would be a cage. It narrows to twelve
/// over its last two levels, so the top of the bottle is rounded where the
/// log tree's is a flat lid. The swelling round the middle is the same
/// ring `place_baobab` lays, full width, and only where the ground leaves
/// it air.
///
/// **The limbs are what the preset adds**: three or four, each out from
/// the top of the bole, up, out again and up, ten to four sixteenths --
/// short thick arms that thin to a twig under a tuft, where the log tree
/// had one log at the root of a branch and one at its end. Walked through
/// faces for the acacia's reason.
///
/// Not a `Grower` tree: the bole is a block of pieces that touch each
/// other on purpose, which is exactly the lattice that type refuses.
///
/// Inside `super::OLD_TREE_REACH`: a limb's tip is three columns out at
/// most and its tuft one more.
pub(crate) fn baobab_branch_cells(variant: u32, rise: impl Fn(i32, i32) -> i32) -> Vec<Cell> {
    let height = baobab_height(variant);
    let mut crown: Vec<Cell> = Vec::new();
    let mut wood: Vec<Cell> = Vec::new();
    let inner = |dx: i32, dz: i32| (0..=1).contains(&dx) && (0..=1).contains(&dz);
    for level in 1..=height {
        let swollen = (2..=height - 2).contains(&level);
        for dz in -1..=2 {
            for dx in -1..=2 {
                if inner(dx, dz) {
                    let width = if level >= height - 1 { 12 } else { 16 };
                    wood.push(((dx, level, dz), branch(width)));
                } else if swollen
                    && ((0..=1).contains(&dx) || (0..=1).contains(&dz))
                    && level > rise(dx, dz)
                {
                    wood.push(((dx, level, dz), branch(16)));
                }
            }
        }
    }
    for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        crown.push(((dx, height + 1, dz), BLOCK_ACACIA_LEAVES));
    }
    const OUT: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let limbs = 3 + ((variant >> 4) & 1) as usize;
    for i in 0..limbs {
        let (dx, dz) = OUT[((variant >> 6) as usize + i) % 4];
        let side = ((variant >> (10 + i as u32)) & 1) as i32;
        let from = (
            if dx > 0 { 1 } else if dx < 0 { 0 } else { side },
            if dz > 0 { 1 } else if dz < 0 { 0 } else { side },
        );
        let path = [
            ((from.0 + dx, height, from.1 + dz), 10),
            ((from.0 + dx, height + 1, from.1 + dz), 8),
            ((from.0 + 2 * dx, height + 1, from.1 + 2 * dz), 6),
            ((from.0 + 2 * dx, height + 2, from.1 + 2 * dz), 4),
        ];
        if path.iter().any(|&((x, y, z), _)| y < rise(x, z) + 2) {
            continue;
        }
        let tip = path[3].0;
        for (tx, ty, tz) in [
            (tip.0, tip.1 + 1, tip.2),
            (tip.0 + 1, tip.1, tip.2),
            (tip.0 - 1, tip.1, tip.2),
            (tip.0, tip.1, tip.2 + 1),
            (tip.0, tip.1, tip.2 - 1),
        ] {
            crown.push(((tx, ty, tz), BLOCK_ACACIA_LEAVES));
        }
        wood.extend(path.iter().map(|&(at, width)| (at, branch(width))));
    }
    crown.extend(wood);
    crown
}

/// Writes a branching baobab into a chunk. See `baobab_branch_cells`.
///
/// The swelling only fills air, as `place_baobab`'s does; the bole and the
/// limbs overwrite.
pub(super) fn place_branch_baobab(
    blocks: &mut [BlockId],
    columns: &ColumnCache,
    lx: i32,
    ground: i32,
    lz: i32,
    variant: u32,
) {
    let height = baobab_height(variant);
    if ground + height + 4 >= CHUNK_SIZE_Y as i32 {
        return;
    }
    let rise = |dx: i32, dz: i32| columns.at(lx + dx, lz + dz).height - ground;
    for ((dx, dy, dz), id) in baobab_branch_cells(variant, rise) {
        let ring = !((0..=1).contains(&dx) && (0..=1).contains(&dz)) && dy <= height;
        put_block(blocks, lx + dx, ground + dy, lz + dz, id, is_branch(id) && !ring);
    }
}

/// Where saplings grow, one root in how many columns.
///
/// **The four broadleaf countries**: the forest, the plain, the swamp, and
/// the birch wood now that a birch's young tree is in birch bark
/// (`tree_stage_cells`). Not the taiga, whose young trees would be the wrong
/// shape as well as the wrong bark; not the bog or the dead wood, where
/// nothing is growing.
///
/// Twice as many roots as the grown trees there, because the clearance
/// round a grown tree refuses most of them in a closed wood -- about one in
/// nine survives in a forest, most of them on a plain -- and what is left
/// is a couple of saplings a chunk in either.
fn sapling_spacing(biome: Biome) -> Option<u32> {
    if !matches!(biome, Biome::Forest | Biome::Plains | Biome::Hills | Biome::Swamp | Biome::BirchForest) {
        return None;
    }
    biome.tree_spacing().map(|trees| (trees / 2).max(8))
}

impl WorldGen {
    /// Whether a sapling is rooted at this column, before the ground has
    /// had its say. On its own salt, for the reason `old_tree_at` gives.
    fn sapling_at(&self, gx: i32, gz: i32, biome: Biome) -> bool {
        let Some(spacing) = sapling_spacing(biome) else {
            return false;
        };
        // Young trees where the grown ones are: a planet's open meadow has
        // neither (`WorldGen::parkland`), or a meadow with no tree in it would
        // be a nursery of them -- and its parkland half as many as the plane's
        // meadow, as its grown trees are.
        let spacing = match biome {
            Biome::Plains if self.lap.is_some() && !self.parkland(gx, gz) => return false,
            Biome::Plains if self.lap.is_some() => (super::PLAINS_PARKLAND_SPACING / 2).max(8),
            _ => spacing,
        };
        hash2(self.wrap_x(gx), gz, self.seed.wrapping_add(0x5A_9119)).is_multiple_of(spacing)
    }

    /// Saplings, including the ones rooted just outside this chunk. See
    /// `place_trees` for why the border is walked.
    ///
    /// **After every grown tree, and it only fills air and leaves**: a
    /// sapling is undergrowth, and one written through a trunk would be
    /// the mistake `place_bushes` is ordered to avoid. Every chunk writes
    /// the trees first and then the saplings in the same order, so the
    /// chunks either side of a border agree about every cell.
    pub(super) fn place_small_trees(
        &self,
        blocks: &mut [BlockId],
        origin_x: i32,
        origin_z: i32,
        columns: &ColumnCache,
    ) {
        for lz in -SAPLING_REACH..CHUNK_SIZE_Z as i32 + SAPLING_REACH {
            for lx in -SAPLING_REACH..CHUNK_SIZE_X as i32 + SAPLING_REACH {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let Column {
                    height: ground,
                    biome,
                    surface,
                    water,
                    ..
                } = columns.at(lx, lz);
                if !self.sapling_at(gx, gz, biome) {
                    continue;
                }
                // The ground a grown tree takes, less the ash: a burnt
                // wood has trunks standing in it, not young growth.
                if ground < water
                    || !matches!(block_kind(surface.top), BLOCK_GRASS | BLOCK_DIRT)
                    || self.is_cave(gx, ground, gz)
                    || ground + 6 >= CHUNK_SIZE_Y as i32
                {
                    continue;
                }
                // Room: no grown tree's root near enough for a limb to
                // touch the stem, no other sapling near enough for a shoot
                // to. From the hash and the column cache alone, so both
                // chunks of a border decide the same -- see the module note.
                let crowded = (-SAPLING_CLEARANCE..=SAPLING_CLEARANCE).any(|dz| {
                    (-SAPLING_CLEARANCE..=SAPLING_CLEARANCE).any(|dx| {
                        let near = columns.at(lx + dx, lz + dz).biome;
                        let (nx, nz) = (gx + dx, gz + dz);
                        let apart = dx.abs().max(dz.abs());
                        let sapling_near = (dx, dz) != (0, 0)
                            && apart <= SAPLING_SPACING_CLEARANCE
                            && self.sapling_at(nx, nz, near);
                        // A grown tree's own clearance: a birch's limbs are
                        // shorter. See `BIRCH_SAPLING_CLEARANCE`.
                        let clearance = if near.tree_kind() == super::TreeKind::Birch {
                            BIRCH_SAPLING_CLEARANCE
                        } else {
                            SAPLING_CLEARANCE
                        };
                        (apart <= clearance && self.tree_at(nx, nz, near)) || sapling_near
                    })
                });
                if crowded {
                    continue;
                }
                // The server's variant, so it can grow what it finds here.
                // **On a planet, at the column the server knows it by** --
                // the world's own, taken round the lap -- because the server
                // asks with that and nothing else, and the planet's own x is
                // half a lap from it (`WorldGen::wrap_world_x`).
                let (vx, vz) = if self.lap().is_some() { self.wrap_off_planet(gx, gz) } else { (gx, gz) };
                let variant = young_tree_variant(vx, vz);
                let rise = |dx: i32, dz: i32| columns.at(lx + dx, lz + dz).height - ground;
                let (log, leaves) = biome.tree_wood();
                for ((dx, dy, dz), id) in in_bark(sapling_cells(variant, leaves, rise), log) {
                    let (x, y, z) = (lx + dx, ground + dy, lz + dz);
                    if x < 0 || z < 0 || x >= CHUNK_SIZE_X as i32 || z >= CHUNK_SIZE_Z as i32 {
                        continue; // the neighbour's to draw
                    }
                    let index = Chunk::index(x as usize, y as usize, z as usize);
                    let here = blocks[index];
                    // Air for anything; a leaf of a grown crown for a twig,
                    // so a sapling under a canopy keeps its stem.
                    if here == BLOCK_AIR || (is_branch(id) && is_leafy(here)) {
                        blocks[index] = id;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "branches_tests.rs"]
mod tests;
