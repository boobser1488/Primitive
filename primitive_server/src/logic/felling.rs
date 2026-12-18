//! Cutting the base of a tree brings the tree down.
//!
//! ## Why this exists
//!
//! Chopping the bottom block out of a trunk used to leave the rest of it
//! standing in the air, and the canopy floating over that. Every player
//! who has ever seen it knows what it looks like, and it is the one
//! thing about trees that nothing in the world explains: a tuft of grass
//! falls when you dig the soil out from under it (see
//! `unsupported_run`), sand falls, a cactus comes down in one piece --
//! and a five-metre trunk hangs there.
//!
//! So it comes down. And because it *falls*, what is left is not the
//! trunk that was standing:
//!
//! - **It is every log it was.** A standing log is a log whether a player
//!   cuts it down piece by piece or brings the tree down from its foot, and
//!   a fall that handed back less taught the player to climb a tree and cut
//!   it from the top. It used to keep two thirds ([`felled_length`] was a
//!   rule of its own, "the rest shattered"), and a player who cut a big
//!   tree down reported what that came to: "с огромного дерева падает 3-4
//!   бревна". What does not fit on the ground beside the stump is dropped
//!   there as logs rather than lost.
//! - **It keeps its bark.** What lands is the wood that was standing --
//!   an oak lands as oak and a birch as birch. It used to land as
//!   `BLOCK_STRIPPED_LOG` on the argument that a trunk hitting the
//!   ground loses its bark, and that was a rule nobody asked for: it
//!   threw away which tree you had cut, and the block it left was
//!   softer than the deadfall the generator scatters, so felling a tree
//!   yourself gave you *different wood* from finding one already down.
//!   Stripping a log is a thing you do to it afterwards (there is a
//!   recipe), not a thing gravity does.
//! - **It lies down.** The logs are written along a horizontal axis, so
//!   they are deadfall: breakable by hand, exactly like the fallen
//!   trunks the generator scatters (see `blocks::BlockDef::felled`).
//!
//! ## A dead tree falls too
//!
//! `Biome::DeadForest` plants bare poles with no crown at all, and for a
//! while felling left them standing: chopping one out at the foot cleared
//! seven blocks and laid three, and "в мёртвом лесу деревья при рубке
//! пропадают" was answered by not felling a crownless trunk at all. That
//! answered the wrong half. The trunk vanished because the fall *kept two
//! thirds of it*, not because it fell; and a pole left standing on air over
//! the cut is the picture this module was written to remove, as the next
//! report said in so many words -- "в мёртвом лесу деревья вообще не
//! падают". Now that a fall lays every log it was, a dead tree comes down
//! exactly as a living one does, and all of it is on the ground beside the
//! stump where a player can see where it went.
//!
//! ## An old tree falls when its whole bole is cut
//!
//! An old tree's bole is two columns by two (`worldgen::place_old_tree`),
//! and its limbs are logs lying out of the bole in the air. Felled a column
//! at a time, each cut took its own column and a canopy box three wide, and
//! left three columns standing on nothing, the limbs hanging off them and
//! the far half of the crown in the air. So a bole is felled as one trunk:
//! **a cut into a bole with a column still standing on the ground is only a
//! cut** -- a tree a quarter cut through does not fall -- and the cut that
//! takes the last foot brings all four columns down, every limb lying off
//! them, and the crown out to the old tree's reach. See [`bole_at`].
//!
//! ## Which way it goes
//!
//! Not "the first free direction", which is what this used to answer and
//! which made every tree in an open field fall north. A tree goes over
//! the way a tree goes over, and [`fell`] scores the four directions in
//! this order:
//!
//! 1. **Room.** How much of the trunk fits before it hits something.
//!    Dominant, because a tree lies as straight as it can and the rest
//!    of it shatters.
//! 2. **Ground.** How many of those cells have something solid under
//!    them. A trunk that lies out over a pit or off a cliff edge is a
//!    trunk hanging in the air, and given the choice it goes the other
//!    way.
//! 3. **Lean.** Which side the crown is heavier on. This is the one that
//!    makes felling *readable*: the canopy is the part a player can see
//!    from the ground, so a tree that leans east and falls east is a
//!    tree they can stand clear of.
//! 4. **Whoever swung the axe.** Only as a tie-break, and deliberately
//!    last: a tree that always fell away from you would be a tree that
//!    can never hurt you, and it can -- see the crushing in
//!    `lib::fell_tree`. What this rule buys is that it never picks your
//!    cell when it had an equally good one to pick.
//!
//! Everything above it is a fact about the world, so the same tree in
//! the same place still falls the same way every time -- which is what
//! makes felling something a player can aim rather than something that
//! happens to them.
//!
//! ### A leaning palm goes the way it leans, before all four
//!
//! "падение пальм не зависит от их наклона". A palm leans towards the
//! lowest of its neighbours (`worldgen::palm_lean`), which on a beach is
//! the sea -- so the lane under its lean is the one lane whose sand falls
//! away from the stump's height, and **Ground** marked it down every time:
//! the trunk went along the shore, or inland, whichever way the crown was
//! not. The crown's own weight (**Lean**) was right and ranked third.
//!
//! So a palm whose course leans half a column or more
//! ([`palm_lean`], read off the same slices it is drawn and walked into as)
//! goes that way whatever the room, the ground or the feller say. What does
//! not fit shatters into spare timber, as any tree's does against a wall;
//! a leaning trunk that could be talked out of its lean by a stone would be
//! the arbitrariness this module removes. **And it lies down the beach**:
//! each log of a palm may sit one lower than the one before, where the sand
//! drops, so the trunk it leaned over the slope lies on the slope rather
//! than hanging a block over it -- and stops at the water, the rest spare.
//! Rejected: *weighing the canopy harder*, which still loses to Ground on
//! every beach; and *putting the lean after Room*, which on an open beach
//! decides nothing Room does not, and on a crowded one sends a palm
//! sideways through the gap for a reason nobody standing under it can see.
//! A straight palm, and every other tree, falls by the four as before.
//!
//! ## Why it is a pure function
//!
//! Everything interesting about felling is a *place*: a tree against a
//! cliff, a tree over a hole, a tree in a forest with no room to fall, a
//! tree at the roof of the world. Each of those is a line here and would
//! be a fixture apiece against a real world -- so [`fell`] takes the
//! world as a closure, exactly as `backpack_cell` does, and hands back a
//! plan rather than performing one.
//!
//! `look` answering `None` means "not loaded", and that is a refusal
//! rather than "empty": a block written into a chunk nobody has is a
//! block the world will regenerate over.
//!
//! ## Cost
//!
//! Bounded and paid once, by the player who swung the axe. A trunk is at
//! most [`MAX_TRUNK`] tall and the canopy search is a box around it, so
//! the worst case is a few hundred cell reads on the one tick somebody
//! finishes chopping -- against the thousands the same tick spends on
//! water and sand.

use std::collections::{HashMap, HashSet};

use primitive_shared::types::{
    block_kind, is_air, is_branch, is_collidable, is_liquid, oriented, Axis, BlockId,
    BLOCK_ACACIA_LEAVES, BLOCK_AIR, BLOCK_BIRCH_LEAVES, BLOCK_BIRCH_LOG, BLOCK_LEAVES, BLOCK_LOG,
    BLOCK_PALM_TRUNK,
    CHUNK_SIZE_Y,
};
use primitive_shared::snag::Fate;
use primitive_shared::worldgen::ACACIA_REACH;

/// The tallest trunk this will walk up.
///
/// Taller than anything the generator makes, and short enough that a
/// column of logs a player stacked by hand is felled rather than walked
/// for ever.
///
/// **Thirty-six, and it was twenty-four** while the tallest tree was an old
/// tree of sixteen. Trees are as tall as their kind at the Earth's scale
/// (`worldgen::Scale`): an old tree's bole reaches thirty, and a walk that
/// stopped at twenty-four left its top six logs and its whole crown standing
/// in the air over the stump.
pub const MAX_TRUNK: i32 = 36;

/// How far from the trunk the canopy is cleared.
///
/// The generator's own `MAX_CANOPY_RADIUS`. Leaves outside that belong
/// to a different tree and are not this one's to take.
pub const CANOPY_RADIUS: i32 = 3;

/// ...and how far above the last log a canopy may reach.
pub const CANOPY_ABOVE: i32 = 3;
/// What felling one tree does to the world.
///
/// Returned rather than performed, so the caller owns the broadcasting,
/// the drops and the order -- and so the whole decision can be checked
/// without a server. Every cell in `cleared` becomes air; every
/// `(cell, block)` in `laid` is written as it stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Felled {
    /// Trunk and canopy cells that are now empty.
    pub cleared: Vec<(i32, i32, i32)>,
    /// The trunk on the ground, already oriented.
    pub laid: Vec<((i32, i32, i32), BlockId)>,
    /// Logs there was no room to lay. The caller drops these as items --
    /// **a tree that falls into a wall still gives you its wood.**
    pub spare: u32,
    /// What wood it was, for those drops. Zero when nothing fell.
    ///
    /// Here rather than worked out again by the caller, because the
    /// caller would have to ask the world what *used* to be standing at
    /// a cell this plan has already emptied.
    pub wood: BlockId,
    /// How many cells of leaves came down with it, so the caller can
    /// decide what they yield.
    pub leaves: u32,
    /// How many twigs came down with it -- the thin pieces of a tree of
    /// branches, which are sticks rather than timber. See
    /// [`sticks_from_twigs`].
    pub twigs: u32,
    /// The wild hives that were stuck to this trunk, and what was in each
    /// (`bees::honey_in`). Their cells are in `cleared` with the rest of the
    /// tree; this is what they held, so the caller can pay for them.
    ///
    /// **Listed apart from the leaves and the twigs because a hive is not a
    /// yield, it is a raid.** A tree that came down with a hive on it has
    /// put a player's hand in the comb whether they meant it or not, and
    /// the caller stings them for it (`lib::sting_from_bees`). Without that
    /// the axe would be the way to take honey without paying the bees, and
    /// the whole of what a hive costs is the bees (`bees`).
    pub hives: Vec<((i32, i32, i32), BlockId)>,
    /// Which way the trunk went, one step along x or z: what the picture of
    /// the fall turns it toward (`fall::TreeFall::toward`). Nought when
    /// nothing was laid.
    pub toward: (i32, i32),
    // **No lips are packed under a felled trunk any more** -- "падающее
    // дерево при приземлении заменяет плавные переходы под собой на полные
    // блоки". There was a list here of the lips under the laid logs, made
    // whole when the logs landed (`types::packs_a_lip`, the rule for a block
    // a player puts down), because over a lip a log lay a quarter of a block
    // above the turf. A placed block stays; a felled log is picked up within
    // the minute, and what it left behind was a hillside of whole steps where
    // the gentle slope had been -- for good, since nothing makes a lip again.
    // A quarter of daylight under a log that is about to be carried off is
    // the cheaper picture. Rejected as well: the log taking the lip's cell,
    // which leaves a hole in the slope instead of a step once it is lifted.
    /// The tree's wood as it stood, cell and block: what is turned over as
    /// one rigid thing and laid where it comes to rest ([`topple`]).
    pub pieces: Vec<((i32, i32, i32), BlockId)>,
    /// How many whole cells the turned tree dropped (negative) or was lifted
    /// (positive) to rest (`fall::TreeFall::drop`).
    pub drop: i32,
}

impl Felled {
    pub fn is_empty(&self) -> bool {
        self.cleared.is_empty() && self.laid.is_empty() && self.spare == 0
    }
}

/// Is this a standing trunk -- a log with its axis upright?
///
/// The axis is what tells a tree from deadfall everywhere else in the
/// game (see `types::break_seconds_with`), and it is what tells one here
/// too: a log lying on the ground is already fallen and felling it again
/// would be a way to turn one tree into two.
///
/// Any wood's log (`wood::is_log`): a fir and a saxaul are felled as an oak
/// is.
#[inline]
pub fn is_standing_trunk(block: BlockId) -> bool {
    primitive_shared::wood::is_log(block) && primitive_shared::types::block_axis(block) == Axis::Y
}

/// Is this the canopy that belongs to a given wood?
///
/// A predicate rather than the leaf itself, because **one wood can wear
/// more than one canopy**: an apple tree is an ordinary broadleaf trunk
/// with apple leaves on it (see `types::BLOCK_APPLE_LEAVES`), and a
/// function returning a single id would fell an orchard tree and leave
/// its crown hanging in the air.
fn is_canopy_of(wood: BlockId, block: BlockId) -> bool {
    match block_kind(wood) {
        BLOCK_BIRCH_LOG => block_kind(block) == BLOCK_BIRCH_LEAVES,
        // A fir's needles and a saxaul's twigs: one crown each.
        primitive_shared::types::BLOCK_FIR_LOG => block_kind(block) == primitive_shared::types::BLOCK_FIR_NEEDLES,
        primitive_shared::types::BLOCK_SAXAUL_LOG => block_kind(block) == primitive_shared::types::BLOCK_SAXAUL_LEAVES,
        primitive_shared::types::BLOCK_PINE_LOG => block_kind(block) == primitive_shared::types::BLOCK_PINE_NEEDLES,
        // ...and a desert poplar's, on the willow's timber (`types::BLOCK_POPLAR_LEAVES`).
        primitive_shared::types::BLOCK_WILLOW_LOG => matches!(
            block_kind(block),
            primitive_shared::types::BLOCK_WILLOW_LEAVES | primitive_shared::types::BLOCK_POPLAR_LEAVES
        ),
        // ...and a prickly pear's crown is its clumps of pads (`opuntia`).
        primitive_shared::types::BLOCK_CACTUS_LOG => block_kind(block) == primitive_shared::types::BLOCK_CACTUS,
        _ => matches!(
            block_kind(block),
            BLOCK_LEAVES
                | primitive_shared::types::BLOCK_APPLE_LEAVES
                | primitive_shared::types::BLOCK_APPLE_LEAVES_FRUIT
                // ...and an acacia, which is an oak's timber under a
                // savanna leaf. See `types::BLOCK_ACACIA_LEAVES`.
                | BLOCK_ACACIA_LEAVES
                // ...and a maple, an oak's timber under a red crown.
                | primitive_shared::types::BLOCK_MAPLE_LEAVES
                // ...and a palm's crown, fruiting or not, and the moss
                // hanging under a swamp tree's: a palm's pieces are
                // timber as an oak's are (`fell_branches`), and moss left
                // under a felled crown is moss hanging from nothing.
                | primitive_shared::types::BLOCK_PALM_FRONDS
                | primitive_shared::types::BLOCK_PALM_COCONUTS
                | primitive_shared::types::BLOCK_HANGING_MOSS
        ),
    }
}

// ---- savanna ----

/// How far above the top of a straight stem an acacia's crown can start.
///
/// The tallest savanna trunk is seven, the stem leaves the vertical two
/// or more blocks up, and the plate sits on the last log -- see
/// `worldgen::place_acacia`. So the plate's lowest leaf is at most six
/// above the bend.
const CROWN_ABOVE_THE_BEND: i32 = 6;

/// The logs of this wood standing one block above `cell`: straight up, or
/// one column across -- the step a crooked stem takes.
fn limbs_above(
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
    (x, y, z): (i32, i32, i32),
    wood: BlockId,
) -> Vec<(i32, i32, i32)> {
    let mut limbs = Vec::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let at = (x + dx, y + 1, z + dz);
            let same_wood = |block: BlockId| {
                is_standing_trunk(block) && block_kind(block) == block_kind(wood)
            };
            if look(at.0, at.1, at.2).is_some_and(same_wood) {
                limbs.push(at);
            }
        }
    }
    limbs
}

/// Is there an acacia's crown over this stem, within the reach of one?
fn acacia_crown_over(
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
    (x, y, z): (i32, i32, i32),
) -> bool {
    (1..=CROWN_ABOVE_THE_BEND).any(|dy| {
        (-ACACIA_REACH..=ACACIA_REACH).any(|dz| {
            (-ACACIA_REACH..=ACACIA_REACH).any(|dx| {
                look(x + dx, y + dy, z + dz)
                    .is_some_and(|block| block_kind(block) == BLOCK_ACACIA_LEAVES)
            })
        })
    })
}

/// How many logs a fall of `pieces` cells of timber gives: all of them.
///
/// **It was two thirds**, on the argument that a tree is a taper and what
/// you carry away is the straight part. Nobody standing at the stump could
/// see the argument; what they saw was that cutting a tree down gave a third
/// less than cutting the same tree apart from a ladder, which makes felling
/// the wrong way to take a tree -- a chore with one right answer, and the
/// wrong one is the one the axe suggests. Kept as a function so the rule is
/// stated in one place and its test says it.
pub fn felled_length(pieces: i32) -> i32 {
    pieces.max(0)
}

/// The four ways a tree can go over, in a fixed order.
///
/// Fixed rather than random: the same tree in the same place falls the
/// same way every time, which is what makes felling something a player
/// can aim rather than something that happens to them. The order runs
/// clockwise from north, and it is the **last** thing consulted -- see
/// the module note for the three that come first.
const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// How one direction scored, ranked in the order the fields are written.
///
/// A tuple would do the same comparison and say none of it. The order of
/// the fields **is** the rule, and `derive(Ord)` on a struct compares
/// them top to bottom -- so the rule is stated once, here, rather than
/// spelt out again in a comparison function that can drift from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Lane {
    /// This is the way a leaning palm leans. Above everything, and false
    /// for every lane of every other tree -- see the module note.
    leaning: bool,
    /// How much of the trunk fits. Dominant among the rest.
    room: usize,
    /// How many of those cells have something solid under them.
    supported: usize,
    /// How heavy the crown is on this side.
    lean: u32,
    /// False if the feller is standing in the way. Ranked as a boolean
    /// rather than a distance: this is a tie-break, not a repulsion.
    clear_of_feller: bool,
}

/// Works out what happens when the base of a tree at `stump` is cut.
///
/// `stump` is the cell the player broke -- it is already gone by the
/// time this runs, and this plans what happens to everything *above*
/// it. Returns an empty plan for anything that is not the bottom of a
/// standing trunk, so the caller can call it unconditionally.
///
/// `feller` is the cell whoever swung the axe is standing in, if
/// anybody did. It is the last of the four things that decide which way
/// the tree goes -- see the module note -- and `None` (a plugin, a mod,
/// a command) simply leaves that tie-break out.
///
/// **Whatever the biome.** This took a `has_canopy` flag, false in the
/// dead forest, and a crownless trunk was not felled at all -- see the
/// module note for why that answered the wrong half of the report.
pub fn fell(
    stump: (i32, i32, i32),
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    feller: Option<(i32, i32)>,
) -> Felled {
    // **A tree of branches comes down by what holds it up**, not by a walk
    // up its trunk -- see `fell_branches`. Asked first: a piece with
    // nothing under it falls in a dead wood as surely as in a live one.
    if let Some(plan) = fell_branches(stump, &look, feller) {
        return plan;
    }
    let mut plan = Felled::default();
    let (x, y, z) = stump;

    // **A hive comes down with the log it was stuck to even when no tree
    // does.** The cut that takes the top log of a trunk, or one column of a
    // bole the rest of which still stands, fells nothing -- and the comb on
    // that log was still left hanging on a cell that is now air. Written at
    // each way out rather than once at the end, because three of the ways
    // out are returns and the last one has to come *after* the lane is
    // chosen (see `take_the_hives`).
    let hive_on_the_cut = |plan: &mut Felled| take_the_hives(plan, std::iter::once(&stump), &look);

    // What is standing on the cut. One log above the cut is a tree; none
    // is a single block somebody placed, and felling that would be a
    // block that turns into a different block for no reason.
    let Some(wood) = look(x, y + 1, z).filter(|&b| is_standing_trunk(b)) else {
        hive_on_the_cut(&mut plan);
        return plan;
    };

    // ---- an old tree's bole ----
    //
    // The columns this trunk is one of: itself alone, or the four of an old
    // tree. A column of them still standing on the ground holds the tree
    // up, and this cut is only the log it took.
    let bole = bole_at(&look, stump, wood);
    let old = bole.len() > 1;
    if bole
        .iter()
        .any(|&(bx, bz)| (bx, bz) != (x, z) && stands_on_the_ground(&look, (bx, y, bz), wood))
    {
        hive_on_the_cut(&mut plan);
        return plan;
    }

    let mut trunk: Vec<(i32, i32, i32)> = Vec::new();
    // The tallest column's run, which is how long the tree lies.
    let mut tallest = 0usize;
    for &(bx, bz) in &bole {
        let before = trunk.len();
        for step in 1..=MAX_TRUNK {
            let at = (bx, y + step, bz);
            if at.1 >= CHUNK_SIZE_Y as i32 {
                break;
            }
            match look(at.0, at.1, at.2) {
                Some(block) if is_standing_trunk(block) && block_kind(block) == block_kind(wood) => trunk.push(at),
                // `None` is an unloaded chunk: stop rather than guess, and
                // fell what is certainly there. A tree that straddles the
                // edge of what is loaded is a tree that comes down in two
                // goes, which is strange once and harmless.
                _ => break,
            }
        }
        tallest = tallest.max(trunk.len() - before);
    }
    if trunk.is_empty() {
        hive_on_the_cut(&mut plan);
        return plan;
    }

    // ---- a crooked trunk ----
    //
    // An acacia's stem leaves the vertical two or three blocks up and
    // carries on across a corner (`worldgen::place_acacia`), so the walk
    // above stops at the bend with the whole crown still standing on the
    // limbs. From there it is followed one block up and at most one
    // column across at a time, which is exactly the step the generator
    // takes.
    //
    // **Only where an acacia crown is over it**, and that condition is
    // the whole safety of it. A gable a player stacks out of logs steps
    // up across corners just as a limb does, and felling the end of a
    // house by its bottom log is the one thing this module must never
    // do; the crown is what tells a tree from a wall. Rejected: following
    // every corner step in every tree, which is simpler and takes the
    // gable; and a timber of its own for the acacia, which would say
    // "crooked tree" in the block itself -- for the price of a third
    // wood, a third plank and a third stack in every chest.
    //
    // The limbs are looked for before the crown, because the limbs are
    // nine reads and the crown is hundreds: an oak's top has leaves
    // across its corners rather than logs, so no oak pays for the scan.
    let mut reach = CANOPY_RADIUS;
    let bend = trunk[trunk.len() - 1];
    if !old && !limbs_above(&look, bend, wood).is_empty() && acacia_crown_over(&look, bend) {
        reach = ACACIA_REACH;
        let mut frontier = vec![bend];
        while let Some(cell) = frontier.pop() {
            for limb in limbs_above(&look, cell, wood) {
                let within = (limb.0 - x).abs() <= ACACIA_REACH
                    && (limb.2 - z).abs() <= ACACIA_REACH
                    && limb.1 - y <= MAX_TRUNK
                    && limb.1 < CHUNK_SIZE_Y as i32;
                if within && !trunk.contains(&limb) {
                    trunk.push(limb);
                    frontier.push(limb);
                }
            }
        }
    }

    // ---- an old tree's limbs ----
    //
    // Logs lying in the air off the bole, followed face to face out of it.
    // Only for a bole: nothing else the generator grows has a lying log up
    // a tree, and a player's lean-to against a trunk is lying logs too.
    let limbs = if old { limbs_of_bole(&look, stump, &trunk, wood) } else { Vec::new() };
    if old {
        reach = primitive_shared::worldgen::OLD_TREE_REACH + 1;
    }

    // ---- the canopy ----
    //
    // Cleared with the trunk, because leaves with nothing under them are
    // the other half of the bug this fixes. Only *this* wood's leaves
    // and only within the radius the generator plants them in, so a tree
    // felled in a wood does not strip its neighbours -- the acacia's
    // reach for an acacia, whose plate hangs beside its root rather than
    // over it.
    let top = trunk.iter().map(|c| c.1).max().unwrap_or(y);
    for ly in (y + 1)..=(top + CANOPY_ABOVE).min(CHUNK_SIZE_Y as i32 - 1) {
        for lz in -reach..=reach {
            for lx in -reach..=reach {
                let at = (x + lx, ly, z + lz);
                if look(at.0, at.1, at.2).is_some_and(|block| is_canopy_of(wood, block)) {
                    plan.cleared.push(at);
                    plan.leaves += 1;
                }
            }
        }
    }
    plan.cleared.extend(trunk.iter().copied());
    plan.cleared.extend(limbs.iter().copied());

    // ---- where it lands ----
    //
    // As long as it stood, and every other log of it -- a bole's other
    // columns, its limbs -- beside the stump as spare. A bole laid out
    // four logs wide would be a wall across the wood.
    let total = felled_length((trunk.len() + limbs.len()) as i32) as u32;
    let length = if old { tallest } else { trunk.len() };
    plan.wood = block_kind(wood);
    plan.pieces = trunk.iter().chain(&limbs).filter_map(|&c| look(c.0, c.1, c.2).map(|b| (c, b))).collect();
    lay_timber(&mut plan, stump, &look, feller, length, total, None);
    topple(&mut plan, stump, &look);
    // **The hives on it come down with it** -- *after* the lane is chosen,
    // for two reasons: `lay_timber` weighs the crown by counting `cleared`
    // (`lean_towards`), and a comb counted as a leaf would tip a tree a cell
    // the wrong way; and the hive is still standing in the world while the
    // lane is measured, so a comb at the stump's own height would block the
    // fall as the trunk it hangs on does. See [`take_the_hives`].
    take_the_hives(&mut plan, trunk.iter().chain(&limbs), &look);
    // **...and the twigs growing out of its sides**, after the lane for the
    // hives' reason. See [`take_the_stubs`].
    take_the_stubs(&mut plan, &trunk, &limbs, wood, &look);
    // ...and the cut itself, which is not in the trunk: the walk starts a
    // cell above it. A hive hung on the very log the axe took is the tree's
    // as much as one two cells higher.
    hive_on_the_cut(&mut plan);
    plan
}

/// The twigs and boughs of this tree's own bark that grow out of the sides
/// of a trunk that is coming down, and whatever piece of branch they carry,
/// added to the plan as twigs.
///
/// **A fir grows stubs on its trunk below the crown**, and the trunk walk
/// takes logs and the canopy box takes leaves -- a piece of branch is
/// neither, so felling a fir left two twigs hanging in the air where the
/// trunk had been, for as long as anybody looked. Pieces of branch are never
/// placed by hand, so one beside a trunk grew there; only this wood's bark
/// is taken, and only a run of pieces nothing else holds up, so a
/// neighbour's limb reaching across stays where it is.
fn take_the_stubs(
    plan: &mut Felled,
    trunk: &[(i32, i32, i32)],
    limbs: &[(i32, i32, i32)],
    wood: BlockId,
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
) {
    let (twig, bough) = primitive_shared::types::OWN_BARK
        .iter()
        .find(|&&(log, _, _)| block_kind(log) == block_kind(wood))
        .map_or((primitive_shared::types::BLOCK_TWIG, primitive_shared::types::BLOCK_BOUGH), |&(_, twig, bough)| (twig, bough));
    let ours = |block: BlockId| block_kind(block) == block_kind(twig) || block_kind(block) == block_kind(bough);
    let tree: HashSet<(i32, i32, i32)> = trunk.iter().chain(limbs).copied().collect();
    let mut taken: HashSet<(i32, i32, i32)> = HashSet::new();
    for &(tx, ty, tz) in trunk.iter().chain(limbs) {
        for (dx, dz) in DIRECTIONS {
            let start = (tx + dx, ty, tz + dz);
            if taken.contains(&start) || tree.contains(&start) || !look(start.0, start.1, start.2).is_some_and(ours) {
                continue;
            }
            let mut pieces = vec![start];
            let mut seen: HashSet<(i32, i32, i32)> = HashSet::from([start]);
            let mut frontier = vec![start];
            let mut held = false;
            while let Some((cx, cy, cz)) = frontier.pop() {
                match look(cx, cy - 1, cz) {
                    Some(under) if !is_branch(under) && is_collidable(under) && !tree.contains(&(cx, cy - 1, cz)) => {
                        held = true;
                        break;
                    }
                    None => {
                        held = true;
                        break;
                    }
                    _ => {}
                }
                for (fx, fy, fz) in FACES {
                    let near = (cx + fx, cy + fy, cz + fz);
                    if tree.contains(&near) || seen.contains(&near) {
                        continue;
                    }
                    if look(near.0, near.1, near.2).is_some_and(ours) {
                        seen.insert(near);
                        pieces.push(near);
                        frontier.push(near);
                        if pieces.len() > MOST_PIECES {
                            held = true;
                            break;
                        }
                    }
                }
                if held {
                    break;
                }
            }
            if held {
                continue;
            }
            plan.twigs += pieces.len() as u32;
            taken.extend(pieces.iter().copied());
            plan.cleared.extend(pieces);
        }
    }
}

/// The wild hives stuck to the cells of a trunk that is coming down, added
/// to the plan.
///
/// **A hive is not held up by anything** (`blocks`, "Hung on a trunk, not
/// stood on anything": there is air under a hive, and that is where the bees
/// go in), so nothing in the world took it down when the tree under it went
/// -- and felling an oak with a hive on it left the comb hanging five cells
/// up in an empty clearing, still filling on the growth clock and still
/// stinging whoever reached it. Nothing said what tree it had been on.
///
/// Rejected: **making a hive propped, so the general support pass takes it.**
/// That pass looks *down*, and a hive's support is the wall beside it; giving
/// it `types::support_at`'s second direction would mean the generator, the
/// placing rules and the collapse pass all learning a third kind of support
/// for one block that is never placed by hand. The tree that carried the hive
/// is the one thing that knows it was there, and it is here.
///
/// Rejected too: **leaving the comb and clearing nothing**, on the argument
/// that a hive is worth more standing. A player who fells the tree has felled
/// the hive; a comb floating over a stump is the picture this whole module
/// exists to remove.
fn take_the_hives<'a>(
    plan: &mut Felled,
    wood: impl Iterator<Item = &'a (i32, i32, i32)>,
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
) {
    for &(tx, ty, tz) in wood {
        for (dx, dz) in DIRECTIONS {
            let at = (tx + dx, ty, tz + dz);
            let Some(hive) = look(at.0, at.1, at.2).filter(|&b| primitive_shared::bees::is_hive(b)) else {
                continue;
            };
            // **Only a hive stuck to *this* cell.** The side is in the id
            // (`types::hive_side`, the direction toward the bark), so a comb
            // on a neighbouring tree whose cell happens to touch this trunk
            // is left where it is -- felling one tree must not rob the tree
            // beside it.
            if primitive_shared::types::hive_side(hive).step() != (-dx, -dz) {
                continue;
            }
            if plan.hives.iter().any(|&(cell, _)| cell == at) {
                continue;
            }
            plan.cleared.push(at);
            plan.hives.push((at, hive));
        }
    }
}

/// The columns of the trunk standing on the cut at `(x, y, z)`: the four of
/// an old tree's bole if this is one, or the cut's own column.
///
/// **A bole is a square of four columns all standing a log over the cut's
/// height**, and nothing else is. Two trees rooted side by side are not one
/// (the generator's spacing puts two trunks on neighbouring columns now and
/// then, and felling one must not wait for the other), and a square of four
/// is what `worldgen::place_old_tree` draws and nothing else does.
fn bole_at(
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
    (x, y, z): (i32, i32, i32),
    wood: BlockId,
) -> Vec<(i32, i32)> {
    let trunk_at = |cx: i32, cz: i32| {
        look(cx, y + 1, cz).is_some_and(|b| is_standing_trunk(b) && block_kind(b) == block_kind(wood))
    };
    for (ox, oz) in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
        let square = [(x + ox, z + oz), (x + ox + 1, z + oz), (x + ox, z + oz + 1), (x + ox + 1, z + oz + 1)];
        if square.iter().all(|&(cx, cz)| trunk_at(cx, cz)) {
            return square.to_vec();
        }
    }
    vec![(x, z)]
}

/// Does the trunk of this wood at `cell` run down, unbroken, to something
/// solid that is not more of it -- is this column still on its feet?
///
/// Asked of a bole's other columns at the cut's height. A column whose foot
/// was cut already, at this height or below it, is standing on air and does
/// not hold the tree.
fn stands_on_the_ground(
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
    (x, y, z): (i32, i32, i32),
    wood: BlockId,
) -> bool {
    let is_this_wood = |b: BlockId| is_standing_trunk(b) && block_kind(b) == block_kind(wood);
    for down in 0..=MAX_TRUNK {
        match look(x, y - down, z) {
            Some(b) if is_this_wood(b) => {}
            // Not loaded: a refusal, as everywhere here -- it holds.
            None => return true,
            Some(b) => return down > 0 && is_collidable(b),
        }
    }
    true
}

/// The most cells of limb one bole's walk follows. An old tree has three or
/// four limbs of two or three logs (`worldgen::place_old_tree`).
const MOST_LIMBS: usize = 32;

/// An old tree's limbs: the logs of its wood lying in the air, joined face
/// to face to its trunk or to each other, no further from the stump than an
/// old tree reaches.
///
/// **Not a log lying on something solid**, which is deadfall and not this
/// tree's -- or a log a player laid on a wall. A limb has air or leaves under
/// it.
fn limbs_of_bole(
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
    (x, y, z): (i32, i32, i32),
    trunk: &[(i32, i32, i32)],
    wood: BlockId,
) -> Vec<(i32, i32, i32)> {
    let reach = primitive_shared::worldgen::OLD_TREE_REACH + 1;
    let lying = |b: BlockId| {
        block_kind(b) == block_kind(wood) && primitive_shared::types::block_axis(b) != Axis::Y
    };
    let mut limbs: Vec<(i32, i32, i32)> = Vec::new();
    let mut frontier: Vec<(i32, i32, i32)> = trunk.to_vec();
    while let Some((cx, cy, cz)) = frontier.pop() {
        for (dx, dy, dz) in FACES {
            let near = (cx + dx, cy + dy, cz + dz);
            if (near.0 - x).abs() > reach || (near.2 - z).abs() > reach || near.1 <= y + 1 {
                continue;
            }
            if limbs.contains(&near) || trunk.contains(&near) {
                continue;
            }
            if !look(near.0, near.1, near.2).is_some_and(lying) {
                continue;
            }
            let resting = look(near.0, near.1 - 1, near.2)
                .is_some_and(|under| is_collidable(under) && !lying(under));
            if resting {
                continue;
            }
            limbs.push(near);
            if limbs.len() >= MOST_LIMBS {
                return limbs;
            }
            frontier.push(near);
        }
    }
    limbs
}

/// Lays `length` logs of `plan.wood` along the best of the four lanes out
/// of the stump, and counts the rest of `total` -- what there was no room
/// for, and every log of the tree past its length -- as spare.
///
/// **Since the tree falls whole (`topple`), what this decides is the lane**:
/// the way it goes, by the four rules of the module note. The logs it lays
/// are the answer for a tree with no pieces to turn, and `topple` lays the
/// tree that stood over them.
///
/// Split out of `fell` so a tree of log cubes and a tree of branches
/// land by the same four rules -- see the module note -- rather than by two
/// copies of them that drift. `heading` is a leaning palm's lean
/// ([`palm_lean`]): that lane wins, and the palm's logs follow the sand down.
fn lay_timber(
    plan: &mut Felled,
    (x, y, z): (i32, i32, i32),
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
    feller: Option<(i32, i32)>,
    length: usize,
    total: u32,
    heading: Option<(i32, i32)>,
) {
    let wood = plan.wood;
    let timber_along = |axis: Axis| oriented(wood, axis);

    // Every direction is scored and the best one wins -- see `Lane` for
    // what "best" is and the module note for why. Scored rather than
    // short-circuited on the first that fits, because "it fits" is the
    // least interesting thing about where a tree lands.
    // The cells a lane's logs would take, stump outwards.
    type Cells = Vec<(i32, i32, i32)>;
    let mut best: Option<(Lane, (i32, i32), Cells)> = None;
    for &(dx, dz) in &DIRECTIONS {
        let mut cells: Vec<(i32, i32, i32)> = Vec::with_capacity(length);
        let mut supported = 0usize;
        let mut height = y;
        for step in 1..=length {
            let (cx, cz) = (x + dx * step as i32, z + dz * step as i32);
            // **A log may lie one lower than the one before**, where the cell
            // it would take and the one under it are both open: a trunk lies
            // down the slope it fell on, as a palm always did over the fall
            // of its beach. One a step, so a trunk lies along a slope and
            // never pours down a cliff face.
            //
            // It was the palm's alone, and every other tree was measured at
            // the stump's own height ("a felled tree lies on the ground it was
            // rooted in"): on a hillside -- terraces a block apart with lips
            // up each rise (`worldgen::lips`) -- that was a trunk laid out a
            // block over the next terrace down, or no lane at all.
            if look(cx, height, cz).is_some_and(is_air) && look(cx, height - 1, cz).is_some_and(is_air) {
                height -= 1;
            }
            // **...and one higher, over a lip**: the rise of a terrace is a
            // lowered block at the stump's height, and a trunk falling up a
            // gentle slope lies on it -- the lip left as it is, `packs_a_lip`
            // asked only whether it is one. Only over a lip: a whole block in the
            // lane is a wall, and the lane ends there as it always has.
            if look(cx, height, cz).is_some_and(|b| primitive_shared::types::packs_a_lip(timber_along(Axis::X), b).is_some())
                && look(cx, height + 1, cz).is_some_and(is_air)
            {
                height += 1;
            }
            match look(cx, height, cz) {
                Some(block) if is_air(block) => {}
                _ => break,
            }
            // ...and what is under it decides whether it is lying on
            // anything. Water counts as nothing: a trunk floating over a
            // pond is the same picture as one floating over a hole -- and a
            // palm, which never loses its lane to that, stops at the water
            // rather than laying a jetty out over the sea.
            match look(cx, height - 1, cz) {
                Some(under) if !is_air(under) && !is_liquid(under) => supported += 1,
                Some(under) if heading.is_some() && is_liquid(under) => break,
                _ => {}
            }
            cells.push((cx, height, cz));
        }
        let lane = Lane {
            leaning: heading == Some((dx, dz)),
            room: cells.len(),
            supported,
            lean: lean_towards(&plan.cleared, (x, z), (dx, dz)),
            clear_of_feller: feller != Some((x + dx, z + dz)),
        };
        if best.as_ref().is_none_or(|(current, _, _)| lane > *current) {
            best = Some((lane, (dx, dz), cells));
        }
    }
    let Some((_, (dx, dz), cells)) = best else {
        plan.spare = total;
        return;
    };
    let room = cells.len();
    // The axis the logs lie along, which is the one they are travelling
    // down. `Axis::of_normal` is the same mapping the mesher uses for a
    // log a player places against a face, so a felled trunk and a placed
    // one are drawn the same way round.
    let axis = Axis::of_normal(dx, 0, dz).unwrap_or(Axis::X);
    plan.toward = (dx, dz);
    // A lip under a log is left a lip: see the note where `Felled` once
    // listed the lips it packed.
    for cell in cells {
        plan.laid.push((cell, timber_along(axis)));
    }
    // ...and the stump's own cell takes the butt of it, if it is free.
    // That is what makes a felled tree read as having come *from* here.
    if room < length && look(x, y, z).is_some_and(is_air) {
        plan.laid.push(((x, y, z), timber_along(axis)));
    }
    plan.spare = total.max(length as u32).saturating_sub(plan.laid.len() as u32);
}

/// How far a turned tree is let drop to find something to rest on: further
/// is a tree over a cliff, which shatters (its wood is spare at the stump).
const MOST_DROP: i32 = 8;

/// **The tree turned over as one rigid thing** (`fall`): every piece of its
/// wood ([`Felled::pieces`]) turned a quarter about the edge of the stump's
/// cell toward the lane `lay_timber` chose, then dropped whole cells until
/// the wood rests on something -- or lifted one, over a lip or a low wall
/// in its way. What it rests on is the world as it is with the tree gone.
/// The lane's own choice is tried first and the other three after it, in
/// the fixed order; a tree that cannot lie any way breaks up, its wood spare
/// at the stump, as a tree that falls into a wall always did.
///
/// This replaces what `lay_timber` laid -- a lane of logs at the stump's
/// height, stepped down where the ground fell away -- with the tree that
/// stood, turned: a limb lies where the limb was, a bole lies as a bole, and
/// nothing bends. See `fall`'s module note for why, and for the leaves.
///
/// A log is turned with the tree: upright it lies along the fall, along the
/// fall it stands up, across it stays across. A bough or a piece of palm
/// lies as a log of the tree's wood along the fall: it is timber, and the
/// thin wood of a branch has no lying shape of its own.
pub fn topple(plan: &mut Felled, stump: (i32, i32, i32), look: &impl Fn(i32, i32, i32) -> Option<BlockId>) {
    topple_clear_of(plan, stump, look, &|_| false, MOST_DROP);
}

/// [`topple`], with cells the tree must not come to rest in -- `keep_clear`
/// says which -- and a drop of its own.
///
/// **For a tree nobody felled** ([`burnt_tree`]). An axe's tree lands where
/// the four rules put it, on the feller too if they stood there: that is
/// the risk of swinging one, and `lib::crush_anyone_under` is the price. A
/// trunk that burnt through on its own has no feller to blame, and one that
/// came down on a player who was only walking through the ash would be the
/// world picking somebody -- so the cells a body stands in count as a wall
/// to the lanes, and a burnt tree with no lane but through somebody stays
/// up. `most_drop` is further for a snag's top, which breaks off half a
/// tree up and has that far to come down before it lies.
fn topple_clear_of(
    plan: &mut Felled,
    stump: (i32, i32, i32),
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
    keep_clear: &dyn Fn((i32, i32, i32)) -> bool,
    most_drop: i32,
) {
    use primitive_shared::types::{block_axis, collision_height, layer_placement, Placement};
    if plan.pieces.is_empty() {
        return;
    }
    let total = plan.pieces.len() as u32;
    let gone: std::collections::HashSet<(i32, i32, i32)> = plan.cleared.iter().copied().collect();
    let first = plan.toward;
    let order = std::iter::once(first).chain(DIRECTIONS.iter().copied().filter(move |&d| d != first));
    for (dx, dz) in order {
        if (dx, dz) == (0, 0) {
            continue;
        }
        let fall = primitive_shared::fall::TreeFall {
            stump,
            toward: (dx as i8, dz as i8),
            drop: 0,
            laid: Vec::new(),
            falling: Vec::new(),
        };
        let along = Axis::of_normal(dx, 0, dz).unwrap_or(Axis::X);
        let lying = |block: BlockId| -> BlockId {
            if !primitive_shared::wood::is_log(block) {
                return oriented(plan.wood, along);
            }
            let axis = match block_axis(block) {
                Axis::Y => along,
                axis if axis == along => Axis::Y,
                axis => axis,
            };
            oriented(block, axis)
        };
        let turned: Vec<((i32, i32, i32), BlockId)> =
            plan.pieces.iter().map(|&(cell, block)| (fall.landed_of(cell), lying(block))).collect();
        let cells: std::collections::HashSet<(i32, i32, i32)> = turned.iter().map(|&(c, _)| c).collect();
        // A cell the tree cannot be in: anything there that a log would not be
        // written over, unless it is the tree itself, coming down.
        let blocked = |dy: i32| {
            turned.iter().any(|&((x, y, z), block)| {
                let at = (x, y + dy, z);
                keep_clear(at)
                    || (!gone.contains(&at)
                        && !look(at.0, at.1, at.2)
                            .is_some_and(|here| matches!(layer_placement(here, block), Some(Placement::Fresh))))
            })
        };
        // ...and resting: some piece of it with something under it that holds
        // a body up, which is not the tree -- **and is not something the log
        // would be written over**. A layer of fallen snow holds a body up a
        // quarter of a block and is pressed out by a log
        // (`types::layer_placement`); counted as a rest, the trunk stopped on
        // the drift and packed it into whole snow blocks no thaw takes.
        let resting = |dy: i32| {
            turned.iter().any(|&((x, y, z), block)| {
                let under = (x, y + dy - 1, z);
                !cells.contains(&(x, y - 1, z))
                    && !gone.contains(&under)
                    && look(under.0, under.1, under.2).is_some_and(|b| {
                        collision_height(b) > 0.0
                            && !is_liquid(b)
                            && !matches!(layer_placement(b, block), Some(Placement::Fresh))
                    })
            })
        };
        let mut dy = 0;
        if blocked(0) {
            if blocked(1) {
                continue;
            }
            dy = 1;
        }
        while !resting(dy) && dy > -most_drop && !blocked(dy - 1) {
            dy -= 1;
        }
        if !resting(dy) {
            continue;
        }
        plan.toward = (dx, dz);
        plan.drop = dy;
        // Resting on a lip is resting on it: the lip stays a lip, the log a
        // quarter over its turf (see the note in `Felled`).
        plan.laid = turned.iter().map(|&((x, y, z), block)| ((x, y + dy, z), block)).collect();
        plan.spare = 0;
        return;
    }
    plan.laid.clear();
    plan.drop = 0;
    plan.spare = total;
}

// ---- trees of branches ----

/// The six cells sharing a face with one.
const FACES: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

/// The most pieces of branch one walk will follow before it gives up and
/// calls what it is walking held.
///
/// A grown tree of branches is under fifty pieces (`worldgen::branches`).
/// The bound is not for one tree: crowns that touch make a wood one piece of
/// wood to a walk, and one cut must not walk a forest -- nor fell one.
const MOST_PIECES: usize = 256;

/// What cutting a cell does to the pieces of branch beside it, or `None` if
/// no piece of branch falls.
///
/// **Whatever no longer stands on anything comes down.** Each piece next to
/// the cut is walked through the pieces it joins; a walk that reaches one
/// standing on solid ground (not another piece, not a leaf) is held, and
/// one that does not is falling. That single rule is every case there is:
///
/// * the foot of a trunk -- the whole tree falls, and its crown with it;
/// * a limb cut through -- the limb beyond the cut falls and the tree stands;
/// * a sapling's foot, by hand -- the stem falls, as sticks;
/// * a twig off the end of a limb -- only the tip past it.
///
/// **Rejected: the trunk walk `fell` does for logs.** It walks up a
/// column from the cut and clears a box of canopy, which knows nothing of a
/// limb reaching sideways out of the box, and nothing of a cut *into* a
/// limb -- the part beyond it would hang in the air, which is the bug this
/// module exists to remove. Pieces of branch are not placeable, so every
/// one was grown and none is a player's wall; the danger the acacia's crown
/// check guards against does not arise.
///
/// What falls: every piece is cleared; the leaves within a column of a
/// falling piece, from one under it to two over (the clumps sit on the
/// tips); and when a grown tree falls from its foot -- a bough among the
/// pieces, and the piece over the cut among them -- the canopy box
/// `fell` clears for a log tree as well. Boughs are timber and land
/// by `lay_timber` from a cut on the ground, or as spare from a cut in the
/// air, where there is no ground at the stump's height to lie along. Twigs
/// are counted for `sticks_from_twigs`.
fn fell_branches(
    stump: (i32, i32, i32),
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
    feller: Option<(i32, i32)>,
) -> Option<Felled> {
    let (x, y, z) = stump;
    let starts: Vec<(i32, i32, i32)> = FACES
        .iter()
        .map(|&(dx, dy, dz)| (x + dx, y + dy, z + dz))
        .filter(|&(nx, ny, nz)| look(nx, ny, nz).is_some_and(is_branch))
        .collect();
    if starts.is_empty() {
        return None;
    }
    // Which walk reached each piece first. A walk that runs into another
    // walk's piece has joined a piece of wood that walk stopped in -- a walk
    // that finishes has visited all of its wood, so the other one stopped,
    // and it stopped because it was held.
    let mut owner: HashMap<(i32, i32, i32), usize> = HashMap::new();
    let mut falling: Vec<(i32, i32, i32)> = Vec::new();
    for (walk, start) in starts.into_iter().enumerate() {
        if owner.contains_key(&start) {
            continue;
        }
        owner.insert(start, walk);
        let mut pieces = vec![start];
        let mut frontier = vec![start];
        let mut held = false;
        'walk: while let Some((cx, cy, cz)) = frontier.pop() {
            match look(cx, cy - 1, cz) {
                Some(under) if !is_branch(under) && is_collidable(under) => {
                    held = true;
                    break;
                }
                // Not loaded: a refusal, as everywhere in this module.
                None => {
                    held = true;
                    break;
                }
                _ => {}
            }
            for (dx, dy, dz) in FACES {
                let near = (cx + dx, cy + dy, cz + dz);
                if near == stump {
                    continue;
                }
                match look(near.0, near.1, near.2) {
                    Some(block) if is_branch(block) => match owner.get(&near) {
                        Some(&other) if other != walk => {
                            held = true;
                            break 'walk;
                        }
                        Some(_) => {}
                        None => {
                            owner.insert(near, walk);
                            pieces.push(near);
                            frontier.push(near);
                            if pieces.len() > MOST_PIECES {
                                held = true;
                                break 'walk;
                            }
                        }
                    },
                    None => {
                        held = true;
                        break 'walk;
                    }
                    _ => {}
                }
            }
        }
        if !held {
            falling.extend(pieces);
        }
    }
    if falling.is_empty() {
        return None;
    }

    let mut plan = Felled::default();
    let boughs = falling
        .iter()
        .filter(|&&(fx, fy, fz)| {
            look(fx, fy, fz).is_some_and(|b| {
                primitive_shared::types::is_bough(b) || block_kind(b) == BLOCK_PALM_TRUNK
            })
        })
        .count();
    // **A palm's crown reaches further than a column from its trunk**: its
    // fronds run out `worldgen::PALM_FROND_REACH` from the top piece, which
    // leans off the root, so neither the column round each piece nor the
    // box round the stump holds all of them. Asked of the pieces that fall,
    // so a palm felled beside another does not strip its neighbour.
    let palm = falling
        .iter()
        .any(|&(fx, fy, fz)| look(fx, fy, fz).is_some_and(|b| block_kind(b) == BLOCK_PALM_TRUNK));
    let around = if palm { primitive_shared::worldgen::PALM_FROND_REACH } else { 1 };
    // ...and which way it leans, asked before the pieces are sorted into the
    // plan, while the world still holds every one of them.
    let heading = if palm { palm_lean(&falling, stump, look) } else { None };
    // An acacia's plate, followed whole below. Asked of the leaf sitting on a
    // falling piece, which is where `branches::acacia_branch_cells` lays it.
    let acacia = falling
        .iter()
        .any(|&(fx, fy, fz)| look(fx, fy + 1, fz).is_some_and(|b| block_kind(b) == BLOCK_ACACIA_LEAVES));
    plan.twigs = (falling.len() - boughs) as u32;
    // **A birch's pieces are birch**, in bark and in timber
    // (`types::birch_branch`): what lands is birch logs, and what is cleared
    // with it is the birch's own leaves. Asked before the leaves are
    // gathered, because an oak's canopy rule would leave a felled birch's
    // whole crown hanging in the air.
    // ...and so is every other bark's (`types::piece_log`): a willow's limbs
    // land as willow and take the willow's leaves with them.
    let wood = falling
        .iter()
        .find_map(|&(fx, fy, fz)| look(fx, fy, fz).and_then(primitive_shared::types::piece_log).filter(|&log| log != BLOCK_LOG))
        .unwrap_or(BLOCK_LOG);

    // Was the cut itself on the ground? Asked here rather than beside the
    // timber it used to serve, because the canopy now turns on it as
    // well -- see `from_the_foot` below.
    let on_the_ground =
        look(x, y - 1, z).is_some_and(|under| !is_branch(under) && is_collidable(under));

    let mut leaves: Vec<(i32, i32, i32)> = Vec::new();
    let mut take = |at: (i32, i32, i32)| {
        if look(at.0, at.1, at.2).is_some_and(|b| is_canopy_of(wood, b)) && !leaves.contains(&at) {
            leaves.push(at);
        }
    };
    for &(fx, fy, fz) in &falling {
        for ly in fy - 1..=fy + 2 {
            for lz in -around..=around {
                for lx in -around..=around {
                    take((fx + lx, ly, fz + lz));
                }
            }
        }
    }
    // **Whether the whole tree came down, rather than a limb off one.**
    //
    // This asked `boughs > 0`, and that was the bug in "ты когда
    // ломаешься маленькое дерево снизу... листва остаётся, снизу она
    // пропадает". A bough is eight sixteenths of wood and up
    // (`types::branch`), and a young tree is thinner than that
    // everywhere: `branches::young_cells(5, 6, ..)` -- stage 1, the five
    // block stem a sapling grows into -- tapers from six to four, so
    // every piece of it is a twig and the count was zero. The box was
    // therefore skipped and the only leaves taken were the ones within a
    // column of a falling piece, which is the stem and whichever two or
    // three sides a limb happens to point at. The rest of the crown --
    // the far side of the mass over the top, two columns out where no
    // limb reached -- stayed in the air over a hole, and the near side
    // vanished. Two halves of one crown behaving differently is exactly
    // what the player described, and it is worse than either half alone.
    //
    // The honest question is not "is there timber in it" but "did this
    // cut take the tree off its feet", and that is `on_the_ground`: the
    // cell that was cut was standing on something solid that is not more
    // wood, and the piece straight above it is falling. A limb cut
    // through never satisfies it -- a limb grows only over air
    // (`branches::young_cells`'s `over_air`, two clear blocks under every
    // piece), so the cell under a limb piece is not ground.
    //
    // Rejected: *widening the column round each piece to the canopy's
    // reach*. It takes the same leaves for a tree felled at the foot and
    // also strips a neighbour's crown when one twig is snapped off a
    // limb, which is the mistake `a_neighbouring_tree_keeps_its_leaves`
    // exists to catch. The box is bounded by the *stump*, so it can only
    // ever reach as far as the tree that stood on it.
    let from_the_foot = on_the_ground && falling.contains(&(x, y + 1, z));
    if from_the_foot {
        // **And the box is the tree's own reach, not the log broadleaf's.**
        // `CANOPY_RADIUS` is `worldgen::MAX_CANOPY_RADIUS`, three, which is
        // how far the canopy of a tree built out of log cubes goes. A tree
        // of branches reaches `BRANCH_REACH` -- five -- because its limbs
        // run three columns out and each carries a mass of leaves two more
        // (`branches::branch_tree_cells`), and five is the number the
        // generator walks its border at. Felled through the narrower box,
        // every grown broadleaf in the world left the outer two columns of
        // each limb's clump hanging over the hole where it had been: the
        // same picture as the young tree above, at the other end of the
        // tree's life, and the reason the count of leaves it reported was
        // short as well.
        //
        // Bounded by the **stump**, so it can never walk: the worst it can
        // reach is exactly as far as a tree rooted here can plant. A
        // neighbour whose crown hangs within five columns of this root
        // loses the part that does, and that is the lenient mistake to
        // make of the two -- a crown the axe trimmed grows back
        // (`logic::growth`), a crown left floating never does.
        let reach = primitive_shared::worldgen::BRANCH_REACH;
        let top = falling.iter().map(|c| c.1).max().unwrap_or(y);
        for ly in (y + 1)..=(top + CANOPY_ABOVE).min(CHUNK_SIZE_Y as i32 - 1) {
            for lz in -reach..=reach {
                for lx in -reach..=reach {
                    take((x + lx, ly, z + lz));
                }
            }
        }
    }
    // **An acacia's plate is taken whole.** It lies on the tip of its limb as
    // wide as the savanna's canopy allows (`branches::acacia_branch_cells`,
    // up to `ACACIA_REACH - 1` round the tip), and the stem is too thin to
    // have a bough among its pieces, so neither the column round each piece
    // nor the canopy box above reaches its rim: felled, a branch acacia left
    // the rim of its plate hanging over the savanna. Nobody saw it while the
    // ordinary world grew its acacias out of logs; the real-acacia felling
    // test did the day it grew them out of pieces. A wider column was tried
    // first and still left a rim -- the plate's radius is the biome's, not a
    // constant here. So the leaves are followed from the one on a falling
    // piece, face to face, no further from the root than an acacia reaches: a
    // flood of this tree's plate, which a neighbour's meets only if they touch.
    if acacia {
        let reach = primitive_shared::worldgen::ACACIA_REACH;
        let mut frontier: Vec<(i32, i32, i32)> = falling.iter().map(|&(fx, fy, fz)| (fx, fy + 1, fz)).collect();
        let mut seen: std::collections::HashSet<(i32, i32, i32)> = std::collections::HashSet::new();
        while let Some(cell) = frontier.pop() {
            if (cell.0 - x).abs() > reach || (cell.2 - z).abs() > reach || !seen.insert(cell) {
                continue;
            }
            if !look(cell.0, cell.1, cell.2).is_some_and(|b| block_kind(b) == BLOCK_ACACIA_LEAVES) {
                continue;
            }
            if !leaves.contains(&cell) {
                leaves.push(cell);
            }
            for (dx, dy, dz) in FACES {
                frontier.push((cell.0 + dx, cell.1 + dy, cell.2 + dz));
            }
        }
    }
    // Sorted, so the same cut sends the same changes in the same order.
    leaves.sort_unstable();
    falling.sort_unstable();
    plan.leaves = leaves.len() as u32;
    plan.cleared = leaves;
    // Copied rather than moved: the pieces are read again below, to find the
    // hives that were stuck to them.
    plan.cleared.extend(falling.iter().copied());

    // An oak's timber, or a birch's: the pieces wear its bark.
    plan.wood = wood;
    let length = felled_length(boughs as i32) as usize;
    if length > 0 {
        if on_the_ground {
            plan.pieces = falling
                .iter()
                .filter_map(|&c| look(c.0, c.1, c.2).map(|b| (c, b)))
                .filter(|&(_, b)| primitive_shared::types::is_bough(b) || block_kind(b) == BLOCK_PALM_TRUNK)
                .collect();
            lay_timber(&mut plan, stump, look, feller, length, length as u32, heading);
            topple(&mut plan, stump, look);
        } else {
            plan.spare = length as u32;
        }
    }
    // ...and the hives, last, for the reason the log path takes them last:
    // the lane is already chosen. **A tree of branches carries them too** --
    // `worldgen::is_trunk`, which is what `place_hives` asks of the column
    // it hangs one on, says yes to a bough as well as to a log -- so a hive
    // left out of this path is a comb over a cleared crown in every wood the
    // generator grows out of pieces.
    take_the_hives(&mut plan, falling.iter().chain(std::iter::once(&stump)), look);
    Some(plan)
}

// ---- trees a fire has burnt out ----

/// What becomes of one tree a fire has burnt out: see [`burnt_tree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Burnt {
    /// The cell of its lowest piece of trunk, which its fate is read off
    /// (`snag::fate`). The server keeps it, so a tree is settled once.
    pub foot: (i32, i32, i32),
    /// The fate it got: the one the foot gave it, or standing whole when that
    /// one had nowhere to put what came down.
    pub fate: Fate,
    /// Cells written where they stand: a conifer's char cubes turned into the
    /// tapering pieces of a snag (`snag::trunk_width`), and its bare branches
    /// (`snag::stubs`).
    pub dressed: Vec<((i32, i32, i32), BlockId)>,
    /// What comes down, and the cell it turns over the edge of -- the top of
    /// the stump, or the broken top of the snag: a plan for the second half
    /// of `lib::fell_tree`, so it falls, lands, crushes and is told exactly
    /// as a felled tree is.
    pub fall: Option<((i32, i32, i32), Felled)>,
}

/// How far a snag's broken top may drop to find the ground: a whole tree's
/// height, where a felled tree's is [`MOST_DROP`]. It breaks off up to
/// three fifths of the way up a trunk and turns over the break, so it lies
/// out at the break's height and comes down from there.
const MOST_DROP_OFF_A_SNAG: i32 = MAX_TRUNK;

/// A cell of a standing tree as a fire finds it or leaves it: a piece of
/// branch of any bark, alive, alight or char, or a log of any wood on end --
/// the conifer's trunk -- alive, alight or char.
fn is_standing_wood(block: BlockId) -> bool {
    use primitive_shared::types::{block_axis, BLOCK_BURNING_LOG, BLOCK_CHARRED_LOG};
    is_branch(block)
        || (block_axis(block) == Axis::Y
            && (primitive_shared::wood::is_log(block) || matches!(block_kind(block), BLOCK_CHARRED_LOG | BLOCK_BURNING_LOG)))
}

/// Is this what a fire leaves of wood: char, of a log, a bough or a twig?
fn is_char(block: BlockId) -> bool {
    use primitive_shared::types::{BLOCK_CHARRED_BOUGH, BLOCK_CHARRED_LOG, BLOCK_CHARRED_TWIG};
    matches!(block_kind(block), BLOCK_CHARRED_LOG | BLOCK_CHARRED_BOUGH | BLOCK_CHARRED_TWIG)
}

/// Is this a block somebody builds a wall of: a log, alive or burnt, or
/// boards. Beside a column of charred cubes it says the column is a corner of
/// a burnt cabin, not a fir.
fn builds_a_wall(block: BlockId) -> bool {
    use primitive_shared::types::{BLOCK_BURNING_LOG, BLOCK_BURNING_PLANKS, BLOCK_CHARRED_LOG, BLOCK_CHARRED_PLANKS};
    primitive_shared::wood::is_log(block)
        || matches!(block_kind(block), BLOCK_CHARRED_LOG | BLOCK_BURNING_LOG | BLOCK_CHARRED_PLANKS | BLOCK_BURNING_PLANKS)
        || primitive_shared::wildfire::fuel(block) == Some(primitive_shared::wildfire::Fuel::Boards)
}

/// What stays of a burnt tree written into it, what comes down off it, and
/// whether the fate could be carried out: see `burnt_tree`.
type Settled = (Vec<((i32, i32, i32), BlockId)>, Option<((i32, i32, i32), Felled)>, bool);

/// **What a fire leaves of the tree whose wood is at `at`**, once nothing of
/// it is burning: `None` while some of it still is, or when it is not a tree
/// this can answer for. See `primitive_shared::snag` for the fates and why
/// they are chosen by the place.
///
/// The tree is every cell of standing wood joined face to face to `at`, and
/// it is one only when all of this holds -- each a refusal, because leaving
/// a burnt thing as the fire left it is always safe and felling the wrong
/// thing never is:
///
/// * **nothing of it is alight** (`wildfire::is_blazing`): a tree goes over
///   when its fire is out, not with half its wood still burning;
/// * **one foot**: one cell of it standing on the ground. Two crowns whose
///   pieces touch are two trees, and which of them this is is not a question
///   it can answer;
/// * **its trunk is char from the foot up**, at least `snag::SHORTEST` of
///   it: a tree whose crown burnt and whose trunk did not stands as it is;
/// * **no wall beside its cubes**: a column of charred logs with boards or
///   logs on end beside it at two heights, or lying logs at three, is the
///   corner of a burnt house (the felling's acacia argument -- a player's
///   wall must never be taken for a tree);
/// * **nothing unloaded** anywhere it looks, as everywhere in this module.
///
/// What comes down comes down by the felling's own rules: the lane by
/// [`lay_timber`], with the fate's side as the heading a palm's lean is, and
/// the rest by [`topple`] -- through no wall and onto nothing but what a log
/// may be written over -- and, being a tree nobody felled, **never into a
/// cell `keep_clear` names**, which is where the players are. A fate that
/// has nowhere to put its fall is not forced: the tree stands whole, with
/// its bare branches.
pub fn burnt_tree(
    at: (i32, i32, i32),
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    keep_clear: impl Fn((i32, i32, i32)) -> bool,
) -> Option<Burnt> {
    use primitive_shared::snag;
    use primitive_shared::types::{branch_width, is_leafy, is_twig, piece_in, BLOCK_CHARRED_LOG};

    let first = look(at.0, at.1, at.2).filter(|&b| is_standing_wood(b))?;
    let mut tree: HashMap<(i32, i32, i32), BlockId> = HashMap::from([(at, first)]);
    let mut frontier = vec![at];
    while let Some((x, y, z)) = frontier.pop() {
        for (dx, dy, dz) in FACES {
            let near = (x + dx, y + dy, z + dz);
            if tree.contains_key(&near) {
                continue;
            }
            let block = look(near.0, near.1, near.2)?;
            if is_standing_wood(block) {
                tree.insert(near, block);
                frontier.push(near);
                if tree.len() > MOST_PIECES {
                    return None;
                }
            }
        }
    }
    if tree.values().any(|&b| primitive_shared::wildfire::is_blazing(b)) {
        return None;
    }
    let mut feet = tree.keys().copied().filter(|&(x, y, z)| {
        !tree.contains_key(&(x, y - 1, z))
            && look(x, y - 1, z).is_some_and(|under| is_collidable(under) && !is_leafy(under) && !is_standing_wood(under))
    });
    let foot = feet.next()?;
    if feet.next().is_some() {
        return None;
    }
    let column: Vec<(i32, i32, i32)> =
        (0..).map(|k| (foot.0, foot.1 + k, foot.2)).take_while(|c| tree.contains_key(c)).collect();
    let height = column.len() as i32;
    if height < snag::SHORTEST || !column.iter().all(|c| is_char(tree[c])) {
        return None;
    }
    // **A wall beside it up the post, not a log or two**: a trunk that fell
    // against another's foot is a log beside one cell of it, and a second
    // that came down across the first lies a cell higher -- two heights of
    // lying char beside a fir that is a fir. So a lying log counts from
    // three heights, and what a wall is built of standing -- a log on end,
    // a board -- from two. The first version counted any log at one height,
    // and in one run in four the pine a burnt fir fell against stood on as
    // a pole of char cubes.
    let walled = |counts: &dyn Fn(BlockId) -> bool| {
        column
            .iter()
            .filter(|&&(x, y, z)| {
                block_kind(tree[&(x, y, z)]) == BLOCK_CHARRED_LOG
                    && DIRECTIONS.iter().any(|&(dx, dz)| look(x + dx, y, z + dz).is_some_and(counts))
            })
            .count()
    };
    let is_log = |b: BlockId| {
        primitive_shared::wood::is_log(b)
            || matches!(block_kind(b), BLOCK_CHARRED_LOG | primitive_shared::types::BLOCK_BURNING_LOG)
    };
    let standing_wall = |b: BlockId| builds_a_wall(b) && (!is_log(b) || primitive_shared::types::block_axis(b) == Axis::Y);
    if walled(&standing_wall) >= 2 || walled(&builds_a_wall) >= 3 {
        return None;
    }

    // What stays standing of a trunk cut to `keep`, written into it, and
    // what comes down off it -- with `false` when there is something over the
    // cut and nowhere for it to lie.
    let settle = |keep: i32, branches: bool, toward: (i32, i32)| -> Settled {
        let keep = keep.clamp(1, height);
        let top = column[keep as usize - 1];
        // What stands: the trunk to the cut, and every piece still joined to
        // it once the trunk over the cut is gone -- a limb out of the snag
        // stays on it, as far as it reaches. What comes down is the trunk
        // over the cut and whatever was joined to the tree only through it,
        // so nothing is left on nothing: what stands is joined to the foot,
        // which is the felling's own rule for what is held.
        let above: HashSet<(i32, i32, i32)> = column[keep as usize..].iter().copied().collect();
        let mut kept: HashSet<(i32, i32, i32)> = column[..keep as usize].iter().copied().collect();
        let mut walk: Vec<(i32, i32, i32)> = kept.iter().copied().collect();
        while let Some((x, y, z)) = walk.pop() {
            for (dx, dy, dz) in FACES {
                let near = (x + dx, y + dy, z + dz);
                if !above.contains(&near) && tree.contains_key(&near) && kept.insert(near) {
                    walk.push(near);
                }
            }
        }
        let mut falling: Vec<(i32, i32, i32)> = tree.keys().copied().filter(|c| !kept.contains(c)).collect();
        falling.sort_unstable();

        let mut dressed: Vec<((i32, i32, i32), BlockId)> = Vec::new();
        for (k, &cell) in column[..keep as usize].iter().enumerate() {
            if block_kind(tree[&cell]) == BLOCK_CHARRED_LOG {
                // Tapered as the whole tree was, not as the snag: a trunk
                // snapped half way up is thick at the break.
                dressed.push((cell, piece_in(BLOCK_CHARRED_LOG, snag::trunk_width(k as i32 + 1, height))));
            }
        }
        // What comes down, first: worked out on the world with the snag
        // dressed but its branches not yet out, so the top lies on the
        // ground and never across a branch of its own snag in the air.
        let fall = if falling.is_empty() {
            Ok(None)
        } else {
            let pieces: Vec<((i32, i32, i32), BlockId)> =
                falling.iter().map(|&c| (c, tree[&c])).filter(|&(_, b)| !is_twig(b)).collect();
            let after = |x: i32, y: i32, z: i32| {
                dressed.iter().find(|&&(c, _)| c == (x, y, z)).map(|&(_, b)| b).or_else(|| look(x, y, z))
            };
            let mut plan = Felled {
                cleared: falling.clone(),
                wood: BLOCK_CHARRED_LOG,
                twigs: (falling.len() - pieces.len()) as u32,
                pieces,
                ..Felled::default()
            };
            if plan.pieces.is_empty() {
                Err(())
            } else {
                let length = (height - keep) as usize;
                let total = plan.pieces.len() as u32;
                lay_timber(&mut plan, top, &after, None, length, total, Some(toward));
                let most_drop = if branches { MOST_DROP_OFF_A_SNAG } else { MOST_DROP };
                topple_clear_of(&mut plan, top, &after, &keep_clear, most_drop);
                if plan.laid.is_empty() {
                    Err(())
                } else {
                    Ok(Some((top, plan)))
                }
            }
        };
        let Ok(fall) = fall else {
            return (dressed, None, false);
        };
        // ...then the branches, round where it will lie.
        let lies: HashSet<(i32, i32, i32)> =
            fall.iter().flat_map(|(_, plan)| plan.laid.iter().map(|&(c, _)| c)).collect();
        if branches {
            for stub in snag::stubs(foot, keep) {
                let from = column[stub.level as usize - 1];
                let trunk = dressed.iter().find(|&&(c, _)| c == from).map_or(tree[&from], |&(_, b)| b);
                let width = branch_width(trunk).unwrap_or(16);
                for (cell, piece) in snag::stub_cells(from, stub, width) {
                    // Only into open air, and the branch stops where it
                    // meets anything: a neighbour, a rock, a body, the top
                    // that broke off it.
                    let open = look(cell.0, cell.1, cell.2).is_some_and(is_air)
                        && !keep_clear(cell)
                        && !lies.contains(&cell)
                        && !tree.contains_key(&cell)
                        && !dressed.iter().any(|&(c, _)| c == cell);
                    if !open {
                        break;
                    }
                    dressed.push((cell, piece));
                }
            }
        }
        (dressed, fall, true)
    };

    let fate = snag::fate(foot, height);
    let (keep, branches, toward) = match fate {
        Fate::Falls { stump, toward } => (stump, false, toward),
        Fate::Snaps { keep, toward } => (keep, true, toward),
    };
    let (dressed, fall, done) = settle(keep, branches, toward);
    if done {
        return Some(Burnt { foot, fate, dressed, fall });
    }
    // Nowhere to put what comes down: it stands whole, with its branches.
    let (dressed, fall, _) = settle(height, true, toward);
    Some(Burnt { foot, fate: Fate::Snaps { keep: height, toward }, dressed, fall })
}

/// How far a palm's course has to lean off its stump, in columns, before
/// the lean decides where it falls.
///
/// **Half a column**: a crown over the stump's own column has no side to go
/// to, and the four rules pick one as they pick for an oak. Every palm the
/// generator grows leans one or two columns (`worldgen::palm_cells` steps
/// once or twice), so none of them is near the line.
const PALM_LEANING: f32 = 0.5;

/// **Which way a felled palm leans**: the side it goes over to, or `None`
/// for one that stands straight.
///
/// Read off the course its bark follows -- `palm::trunk_slices`, the same
/// slices it was drawn and walked into as -- from the middle of the stump's
/// column to where the course comes out of the top of its highest piece.
/// Direction and size both: the size is what tells a lean from a straight
/// trunk (`PALM_LEANING`), and the larger of its two parts is the side.
///
/// Rejected: *the column of the top piece alone*. It is the same answer for
/// every palm the generator grows today, and the wrong one for a trunk whose
/// last step comes back -- the course is what a player sees leaning, and a
/// number read from somewhere else is a second opinion that can drift.
fn palm_lean(
    falling: &[(i32, i32, i32)],
    (x, _, z): (i32, i32, i32),
    look: &impl Fn(i32, i32, i32) -> Option<BlockId>,
) -> Option<(i32, i32)> {
    let &(tx, ty, tz) = falling
        .iter()
        .filter(|&&(fx, fy, fz)| look(fx, fy, fz).is_some_and(|b| block_kind(b) == BLOCK_PALM_TRUNK))
        .max_by_key(|&&(fx, fy, fz)| (fy, fx, fz))?;
    let top = look(tx, ty, tz)?;
    let near = |dx: i32, dy: i32, dz: i32| look(tx + dx, ty + dy, tz + dz).unwrap_or(BLOCK_AIR);
    let [ox, oz] = primitive_shared::palm::trunk_slices(top, near).last()?.offset;
    let (lx, lz) = ((tx - x) as f32 + ox, (tz - z) as f32 + oz);
    if lx.hypot(lz) < PALM_LEANING {
        return None;
    }
    Some(if lx.abs() >= lz.abs() { (lx.signum() as i32, 0) } else { (0, lz.signum() as i32) })
}

/// What the twigs of a felled tree of branches leave behind: one stick for
/// every two, rounded up.
///
/// **Rounded up so a sapling is always worth pulling.** The twig a hand
/// breaks gives its own stick (`blocks`, the twig's `drop`); the one or two
/// above it that fall with it give one more. More than one a twig and a
/// grown tree's forty pieces would be a pack of sticks for one cut -- the
/// mess `sticks_from` refuses for leaves.
pub fn sticks_from_twigs(twigs: u32) -> u32 {
    twigs.div_ceil(2)
}

/// How heavy the crown is on one side, in cells.
///
/// Counted off the canopy this fall is *already* taking down, which is
/// the only honest measure of the tree's own lean: leaves outside the
/// radius belong to a neighbour and leaves of another wood belong to
/// another tree, and both were filtered out when the plan was built.
///
/// The test is the sign of the dot product, so a cell counts for the two
/// directions it is between rather than only for the nearer axis. A
/// crown hanging to the north-east should make *both* north and east
/// better than south, and it does.
fn lean_towards(canopy: &[(i32, i32, i32)], (x, z): (i32, i32), (dx, dz): (i32, i32)) -> u32 {
    canopy
        .iter()
        .filter(|(cx, _, cz)| (cx - x) * dx + (cz - z) * dz > 0)
        .count() as u32
}

/// What a cleared canopy leaves behind, given how many cells came down.
///
/// One stick per handful of leaves, which is what a fallen crown is
/// actually good for and is the same thing pulling leaves apart by hand
/// gives. Deliberately not one per cell: a five-metre tree is a couple
/// of hundred cells of canopy, and a fistful of a hundred sticks is not
/// a reward, it is a mess to sort out.
pub fn sticks_from(leaves: u32) -> u32 {
    leaves / 16
}

// ---- a palm's crown ----

/// A frond, fruiting or picked, or a cluster of coconuts: what a palm's crown
/// is made of. The picked frond is the frond's kind with a variant, so the
/// kind answers for both.
fn is_palm_crown(block: BlockId) -> bool {
    matches!(
        block_kind(block),
        primitive_shared::types::BLOCK_PALM_FRONDS | primitive_shared::types::BLOCK_PALM_COCONUTS
    )
}

/// The most cells of crown one walk follows before it calls what it walked
/// held. A crown is under thirty cells (`worldgen::palm_cells`); the bound is
/// for a grove whose crowns touch, which one broken frond must not walk.
const MOST_CROWN: usize = 128;

/// **The cells of a palm's crown that nothing holds up any more**, after the
/// cell at `broken` was emptied -- the crown that has to come down.
///
/// "пальмовые листья не осыпаются после уничтожения основы листа". A crown is
/// held by its **heart**: the cell of it sitting on the top piece of the trunk,
/// out of which the star of fronds and the coconuts grow. Felling handles a
/// trunk cut below the top (`fell_branches` takes the crown with the pieces),
/// and nothing handled the other two ways a crown loses its footing: the heart
/// itself broken, or the top piece under it -- which has a piece under it and
/// so is not a fall to `fell_branches`. Either way the fronds and the
/// coconuts stayed in the air round a hole, which is the picture felling was
/// written to remove from every other tree.
///
/// The rule: the crown cells touching the broken cell are walked through the
/// crown cells they touch, **across edges and corners too** -- a frond's tip
/// hangs one lower than the arm it droops from, and meets it only at an edge.
/// A walk that reaches a cell sitting on a palm's trunk is held; so is one
/// that reaches ground nobody has loaded (a refusal, as everywhere in this
/// module), runs further from the break than two frond-reaches, or runs into
/// cells another walk already stopped in. Everything a free walk visited
/// falls.
///
/// Three rules were weighed:
///
/// * *A box of fronds round the heart, cleared when the heart goes.* Right for
///   the palm the generator grows today, and wrong the day its star changes
///   shape -- and a frond that drooped one row lower than the box would hang.
/// * *Anything within a frond's reach of a trunk stays.* Breaking the heart
///   would then leave the whole star standing on a trunk that is still there,
///   which is exactly the report.
/// * **A walk to a heart (chosen)**, the shape `fell_branches` already takes
///   for a tree of branches. It asks the crown what it is joined to rather than
///   where it is expected to be. A neighbour's crown that touches this one holds
///   both, which is the lenient mistake: a frond left up is a frond a player
///   can still break, a neighbour's crown stripped is a tree ruined.
pub fn unheld_palm_crown(
    broken: (i32, i32, i32),
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
) -> Vec<(i32, i32, i32)> {
    let (bx, by, bz) = broken;
    let across = 2 * primitive_shared::worldgen::PALM_FROND_REACH;
    let upright = primitive_shared::worldgen::PALM_FROND_REACH;
    let around = || {
        (-1..=1).flat_map(|dy| (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (dx, dy, dz))))
    };
    let mut owner: HashMap<(i32, i32, i32), usize> = HashMap::new();
    let mut falling: Vec<(i32, i32, i32)> = Vec::new();
    for (walk, (dx, dy, dz)) in around().enumerate() {
        let start = (bx + dx, by + dy, bz + dz);
        if start == broken || owner.contains_key(&start) || !look(start.0, start.1, start.2).is_some_and(is_palm_crown) {
            continue;
        }
        owner.insert(start, walk);
        let mut crown = vec![start];
        let mut frontier = vec![start];
        let mut held = false;
        'walk: while let Some((cx, cy, cz)) = frontier.pop() {
            match look(cx, cy - 1, cz) {
                Some(under) if block_kind(under) == BLOCK_PALM_TRUNK => {
                    held = true;
                    break;
                }
                None => {
                    held = true;
                    break;
                }
                _ => {}
            }
            for (nx, ny, nz) in around() {
                let near = (cx + nx, cy + ny, cz + nz);
                if near == broken {
                    continue;
                }
                match look(near.0, near.1, near.2) {
                    Some(block) if is_palm_crown(block) => match owner.get(&near) {
                        Some(&other) if other != walk => {
                            held = true;
                            break 'walk;
                        }
                        Some(_) => {}
                        None => {
                            let far = (near.0 - bx).abs() > across
                                || (near.2 - bz).abs() > across
                                || (near.1 - by).abs() > upright;
                            if far || crown.len() >= MOST_CROWN {
                                held = true;
                                break 'walk;
                            }
                            owner.insert(near, walk);
                            crown.push(near);
                            frontier.push(near);
                        }
                    },
                    None => {
                        held = true;
                        break 'walk;
                    }
                    _ => {}
                }
            }
        }
        if !held {
            falling.extend(crown);
        }
    }
    falling.sort_unstable();
    falling
}

/// How far from a cut an orphaned crown is looked for, across and up: an
/// old tree's crown is the widest thing the world grows.
const ORPHAN_REACH: i32 = 9;

/// **The leaves round `broken` that are joined to no wood any more**: a
/// crown left in the air when the bough or the log it hung on was cut.
///
/// "Деревья оставляют летающую листву": felling (`fell`) takes a crown down
/// with a trunk cut from the foot, and `unheld_palm_crown` a palm's; a bough
/// broken off a branching tree, a trunk cut down from the top by somebody up
/// a ladder, or the last log of a stump taken from under a crown the fall
/// did not reach, all left their leaves hanging where they were. So **every
/// break asks the leaves next to the cell what they still hang on**.
///
/// Each crown touching the cut is walked through its leaves -- across edges
/// and corners, as a crown is seen -- and is **held** the moment a leaf of
/// it touches wood (a log or a piece of branch), the walk reaches a chunk
/// nobody has loaded, runs further than [`ORPHAN_REACH`] or grows past
/// [`MOST_ORPHANED`]. Every leaf of a crown that is not held comes down.
///
/// Rejected: **Minecraft's decay**, a distance number in every leaf and a
/// leaf a tick forgetting it -- a value stored in every canopy cell of the
/// world, and a wood that thins for minutes after one cut. A crown that has
/// lost its wood is decided by one walk on the cut that took it.
pub fn orphaned_crown(
    broken: (i32, i32, i32),
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
) -> Vec<(i32, i32, i32)> {
    use primitive_shared::types::{is_canopy, is_palm_crown};
    let (bx, by, bz) = broken;
    let around = || (-1..=1).flat_map(|dy| (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (dx, dy, dz))));
    let leaf = |block: BlockId| is_canopy(block) && !is_palm_crown(block);
    let wood = is_wood;
    let mut seen: std::collections::HashSet<(i32, i32, i32)> = std::collections::HashSet::new();
    let mut falling = Vec::new();
    for (dx, dy, dz) in around() {
        let start = (bx + dx, by + dy, bz + dz);
        if start == broken || seen.contains(&start) || !look(start.0, start.1, start.2).is_some_and(leaf) {
            continue;
        }
        seen.insert(start);
        let mut crown = vec![start];
        let mut frontier = vec![start];
        let mut held = false;
        'walk: while let Some((cx, cy, cz)) = frontier.pop() {
            for (nx, ny, nz) in around() {
                let near = (cx + nx, cy + ny, cz + nz);
                if near == broken {
                    continue;
                }
                let Some(block) = look(near.0, near.1, near.2) else {
                    held = true;
                    break 'walk;
                };
                if wood(block) {
                    held = true;
                    break 'walk;
                }
                if !leaf(block) || seen.contains(&near) {
                    continue;
                }
                let far = (near.0 - bx).abs() > ORPHAN_REACH
                    || (near.2 - bz).abs() > ORPHAN_REACH
                    || (near.1 - by).abs() > ORPHAN_REACH;
                if far || crown.len() >= MOST_ORPHANED {
                    held = true;
                    break 'walk;
                }
                seen.insert(near);
                crown.push(near);
                frontier.push(near);
            }
        }
        if !held {
            falling.extend(crown);
        }
    }
    falling.sort_unstable();
    falling
}

/// The most leaves one orphaned crown may hold before the walk gives up and
/// calls it held: an old oak's crown, with room. A palm's star is smaller
/// (`MOST_CROWN`); a broadleaf's is not.
const MOST_ORPHANED: usize = 900;

/// Wood a crown hangs on: a log standing or lying, a piece of branch, a
/// palm's trunk.
pub fn is_wood(block: BlockId) -> bool {
    primitive_shared::wood::is_log(block) || is_branch(block) || block_kind(block) == BLOCK_PALM_TRUNK
}

#[cfg(test)]
mod orphan_tests {
    use super::*;
    use std::collections::HashMap;

    fn world(cells: &[((i32, i32, i32), BlockId)]) -> impl Fn(i32, i32, i32) -> Option<BlockId> + '_ {
        let map: HashMap<(i32, i32, i32), BlockId> = cells.iter().copied().collect();
        move |x, y, z| Some(*map.get(&(x, y, z)).unwrap_or(&BLOCK_AIR))
    }

    /// A trunk four tall at the origin with a crown of leaves round its top.
    fn tree() -> Vec<((i32, i32, i32), BlockId)> {
        let mut cells: Vec<((i32, i32, i32), BlockId)> = (1..=4).map(|y| ((0, y, 0), BLOCK_LOG)).collect();
        for x in -2..=2 {
            for z in -2..=2 {
                for y in 4..=5 {
                    if (x, z) != (0, 0) || y == 5 {
                        cells.push(((x, y, z), BLOCK_LEAVES));
                    }
                }
            }
        }
        cells
    }

    #[test]
    fn a_crown_still_on_its_trunk_stays_up() {
        let cells = tree();
        // A leaf broken out of the crown leaves the crown on its trunk.
        let mut without_leaf = cells.clone();
        without_leaf.retain(|(at, _)| *at != (2, 4, 2));
        assert!(orphaned_crown((2, 4, 2), world(&without_leaf)).is_empty());
    }

    #[test]
    fn a_crown_whose_last_log_is_cut_comes_down_whole() {
        // Cut down from the top: the logs gone one by one, the last of them
        // the one the crown was on.
        let cells: Vec<_> = tree().into_iter().filter(|(_, block)| *block != BLOCK_LOG).collect();
        let falling = orphaned_crown((0, 4, 0), world(&cells));
        assert_eq!(falling.len(), cells.len(), "{} of {} leaves came down", falling.len(), cells.len());
    }

    #[test]
    fn a_neighbours_crown_touching_this_one_holds_both() {
        let mut cells: Vec<_> = tree().into_iter().filter(|(_, block)| *block != BLOCK_LOG).collect();
        // A second tree whose crown touches this one at the edge.
        cells.push(((5, 4, 0), BLOCK_LOG));
        cells.push(((4, 4, 0), BLOCK_LEAVES));
        cells.push(((3, 4, 0), BLOCK_LEAVES));
        assert!(orphaned_crown((0, 4, 0), world(&cells)).is_empty());
    }
}

#[cfg(test)]
#[path = "felling_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "felling_burnt_tests.rs"]
mod burnt_tests;
