//! The prickly pear: the desert's cactus, as a plant that is grown, picked
//! and planted rather than a green post that happens to be in the way.
//!
//! ## What it is
//!
//! An opuntia is **flat pads joined edge to edge**: each pad (a cladode) is a
//! thick oval leaf of stem, and a new one grows out of the top rim of an old
//! one, turned to it. So a plant is a clump, not a column: one pad stuck in
//! the sand, then two, then a knot of four that flowers yellow in the warm
//! months and sets red-purple fruit -- tunas -- along the rims. A clump that
//! is left alone puts a pad down beside itself, or one up on top, and a stand
//! of them is three cells tall at most.
//!
//! The id is still `BLOCK_CACTUS` (13), so every saved desert loads: a cell
//! of the old column is variant 0, and variant 0 is [`Stage::Grown`]. A
//! column of three becomes three grown clumps stacked, each standing on the
//! one under it the way the column did (`types::can_grow_on`), so nothing
//! loads floating and nothing has to be rewritten on the way in.
//!
//! ## What it is for -- the decisions
//!
//! * **A pad is a meal or a plant.** Cut, a clump gives its pads
//!   ([`pads_held`]). A pad roasted on the embers is a meal (`crafting`'s
//!   "roast a pad" -- the fire takes the spines off, which is how nopal is
//!   eaten), and the same pad pushed into sand is a new plant
//!   ([`as_planted`]), which is how an opuntia really spreads. Eat it today or
//!   pick from it next summer: the one thing in the pack cannot be both.
//! * **Fruit, or the plant.** A clump in fruit is picked by hand
//!   (`types::picks_by_hand`): the fruit comes off and the clump stays to
//!   fruit again. Cut instead, it gives the fruit *and* its pads, and is gone.
//! * **A knife, or the price.** The fruit is covered in glochids, the fine
//!   barbed hairs every opuntia has, and a bare hand that picks or cuts one
//!   is pricked (`types::nettle_stings`) -- the nettle's bargain on the
//!   desert's terms. With a blade the pad is cut and the fruit taken off
//!   without being held.
//! * **Water in the desert.** A tuna is mostly juice (`food::water_in`): a
//!   stand of opuntia is the desert's well in the months it fruits, and only
//!   then. A player crossing the dunes in winter carries water.
//!
//! Rejected:
//!
//! * **The pad eaten raw.** A placeable block that is also food makes one
//!   right click two gestures, and the client would have to guess which a
//!   player meant -- planting the meal or eating the cutting. The fire is the
//!   line between the two, and it is a real one: raw nopal is spines.
//! * **Pricking on touch.** The old column never pricked anybody who walked
//!   into it and nobody asked for it to; a desert where brushing a plant costs
//!   health is a desert walked round, which is no decision. The hand that
//!   reaches into the plant pays, the body passing it does not.
//! * **Arrangement in the id.** Three variant bits are the stage
//!   ([`Stage`]); which way the pads face is the cell's own hash
//!   ([`turn_of`]), which cannot change, so a clump does not reshuffle as it
//!   grows -- the pads it had are the pads it keeps, and new ones appear.
//!
//! ## The shape, on the texel grid
//!
//! Every pad is a voxel oval two sixteenths thick, laid row by row on whole
//! sixteenths ([`Pad::rows`]), so its edge steps the way a picture sixteen
//! texels across steps; leaning pads are sheared rows, not tilted boxes. The
//! client draws exactly [`pieces`], the collider is their box ([`body`]), and
//! the aim is the same box -- one description, three readers.

use crate::types::{block_kind, BlockId, BLOCK_CACTUS, VARIANT_MASK, VARIANT_SHIFT};

/// Where a clump is in its life. The variant of `BLOCK_CACTUS`.
///
/// **Grown is nought**, because nought is what every cactus in every save
/// written before this was: the migration is the encoding, not a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    /// Three pads on a woody stem, nothing on them. What the world grows and
    /// every old save holds.
    Grown,
    /// One pad pushed into the sand: what a player plants.
    Cutting,
    /// A second pad off the first.
    Pair,
    /// Three.
    Young,
    /// Grown, and in flower.
    Flowering,
    /// Grown, with ripe fruit on its rims.
    Fruiting,
}

impl Stage {
    /// Every stage, in the order the variant numbers them.
    pub const ALL: [Stage; 6] =
        [Stage::Grown, Stage::Cutting, Stage::Pair, Stage::Young, Stage::Flowering, Stage::Fruiting];

    fn bits(self) -> BlockId {
        match self {
            Stage::Grown => 0,
            Stage::Cutting => 1,
            Stage::Pair => 2,
            Stage::Young => 3,
            Stage::Flowering => 4,
            Stage::Fruiting => 5,
        }
    }

    /// How many pads a clump at this stage has.
    pub fn pads(self) -> u8 {
        match self {
            Stage::Cutting => 1,
            Stage::Pair => 2,
            // A grown clump is a young one whose first pad has gone woody
            // into the stem it stands on (`TRUNK`): three pads, on a stem.
            Stage::Young | Stage::Grown | Stage::Flowering | Stage::Fruiting => 3,
        }
    }
}

/// The stage of a cactus, or `None` for anything else -- and for a variant
/// no stage spends, which `types::is_known_block` refuses on the wire.
#[inline]
pub fn stage(id: BlockId) -> Option<Stage> {
    if block_kind(id) != BLOCK_CACTUS || id & !VARIANT_MASK != BLOCK_CACTUS {
        return None;
    }
    Stage::ALL.get(((id & VARIANT_MASK) >> VARIANT_SHIFT) as usize).copied()
}

/// A cactus at `stage`.
#[inline]
pub fn at_stage(stage: Stage) -> BlockId {
    BLOCK_CACTUS | (stage.bits() << VARIANT_SHIFT)
}

/// A pad, just planted.
pub const CUTTING: BlockId = BLOCK_CACTUS | (1 << VARIANT_SHIFT);

/// Is this a clump grown to its full four pads -- bare, in flower or in fruit?
/// The only stage that spreads, and the only one a pad grows on top of.
#[inline]
pub fn is_grown(id: BlockId) -> bool {
    matches!(stage(id), Some(Stage::Grown | Stage::Flowering | Stage::Fruiting))
}

/// What a placement of a pad puts in the ground, whatever stage the client
/// named: a cutting. **The stage is the one thing a placement may not
/// choose** -- a client that sent a clump in fruit would be planting a
/// harvest -- so the server writes this over what it was asked for.
#[inline]
pub fn as_planted(id: BlockId) -> BlockId {
    if block_kind(id) == BLOCK_CACTUS {
        CUTTING
    } else {
        id
    }
}

/// **A pad is planted in the ground, never stood on a plant.** Whether a
/// placement of `held` on `under` is refused for that: a pad on a clump, or
/// on its tree's wood.
///
/// "Опунцию можно ставить друг на друга -- выходит странная башня без
/// соединений": `types::can_grow_on` lets a clump stand on a clump and on a
/// limb, because that is how the plant itself grows -- a grown clump puts a
/// pad up on its own rim, and a tree's crown stands on its wood -- and the
/// placement asked the same question. So a hand could stack cuttings, and a
/// cutting is one pad on the middle of its cell with nothing under its foot
/// to meet: a column of loose paddles a sixteenth apart, unlike anything the
/// plant grows. Refused rather than drawn joined, **because the joint is the
/// plant's to make**: a pad on a clump is the clump's own growth, on its rim
/// and turned to it (`pads`), and a crown is the tree's; neither is a thing a
/// hand pushes a cutting into. The rule stays as it was for the growth, the
/// generator and every saved stand.
#[inline]
pub fn refuses_planting_on(held: BlockId, under: BlockId) -> bool {
    block_kind(held) == BLOCK_CACTUS
        && (block_kind(under) == BLOCK_CACTUS
            || crate::types::piece_log(under) == Some(crate::types::BLOCK_CACTUS_LOG))
}

/// What this stage becomes next on the growing clock (`types::ripens_into`):
/// a pad at a time to a grown clump, then flower, then fruit. A clump in
/// fruit waits to be picked.
#[inline]
pub fn next(id: BlockId) -> Option<BlockId> {
    Some(at_stage(match stage(id)? {
        Stage::Cutting => Stage::Pair,
        Stage::Pair => Stage::Young,
        Stage::Young => Stage::Grown,
        Stage::Grown => Stage::Flowering,
        Stage::Flowering => Stage::Fruiting,
        Stage::Fruiting => return None,
    }))
}

/// The air a clump at this stage needs before its clock runs, in degrees.
///
/// **Fifteen to grow a pad and twenty-two to flower.** An opuntia puts on
/// pads through most of a desert year and flowers in its hottest weeks; the
/// second line is the season. In the erg that is most of the summer and the
/// afternoons of spring and autumn; in a temperate meadow it is a few hot
/// afternoons a year, so a pad carried north grows into a clump and very
/// nearly never fruits -- which is the reason to go south for the fruit.
/// The fruit itself sets on the flower's clock, in the same warmth.
pub fn grows_above_c(id: BlockId) -> Option<f32> {
    Some(match stage(id)? {
        Stage::Cutting | Stage::Pair | Stage::Young => PAD_GROWS_C,
        Stage::Grown | Stage::Flowering => FLOWERS_C,
        Stage::Fruiting => return None,
    })
}

/// See [`grows_above_c`].
pub const PAD_GROWS_C: f32 = 15.0;
/// See [`grows_above_c`].
pub const FLOWERS_C: f32 = 22.0;

/// How many pads cutting this cell gives: one a pad, and the woody stem of a
/// grown clump stays in the sand -- so cutting a clump to plant a stand is
/// three new plants for one, and planting those is the season's work.
#[inline]
pub fn pads_held(id: BlockId) -> u8 {
    match stage(id) {
        Some(Stage::Cutting) => 1,
        Some(Stage::Pair) => 2,
        Some(_) => 3,
        None => 0,
    }
}

/// How many fruit a clump in fruit carries: two along the rim of each pad
/// that grew out of its first.
pub const FRUIT_ON_A_CLUMP: u8 = 4;

/// How many fruit this cell holds -- what a pick takes, and what cutting it
/// drops beside its pads.
#[inline]
pub fn fruit_held(id: BlockId) -> u8 {
    if stage(id) == Some(Stage::Fruiting) {
        FRUIT_ON_A_CLUMP
    } else {
        0
    }
}

/// What a hand takes off a clump in fruit, and what it leaves: the fruit, and
/// the bare clump to flower again next warm spell. `None` for a clump with no
/// fruit on it, which a right click does not pick.
#[inline]
pub fn pick(id: BlockId) -> Option<(BlockId, u32, BlockId)> {
    (fruit_held(id) > 0).then(|| (crate::types::BLOCK_PRICKLY_PEAR, u32::from(fruit_held(id)), at_stage(Stage::Grown)))
}

// ---- the shape ----

/// What a piece of a clump is made of: the four pictures the model wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matter {
    Pad,
    /// The woody stem an old clump stands on: grey-brown bark.
    Bark,
    Flower,
    Fruit,
}

/// One box of a clump, in sixteenths of its cell, on the texel grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub matter: Matter,
}

/// One pad, before it is cut into rows: a flat paddle standing on its narrow
/// end. In sixteenths.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pad {
    /// Thin along x (the pad's face looks east and west) rather than along z.
    pub thin_x: bool,
    /// The middle of its foot along the axis it is wide in.
    pub along: f32,
    /// The middle of its thickness, on the axis it is thin in.
    pub depth: f32,
    /// The height of its foot.
    pub foot: f32,
    pub width: f32,
    pub height: f32,
    /// How far its top stands to one side of its foot, in sixteenths: the
    /// pads of a clump fan out from the one they grow on.
    pub lean: f32,
    /// ...and how far it stands out of its own plane, along the axis it is
    /// thin in: a pad leaning away from the limb it grows on, or a woody
    /// segment of a limb going out at an angle (`crown_pieces`).
    pub tilt: f32,
    /// How thick it is, in sixteenths: [`PAD_THICKNESS`] for a green pad, more
    /// for an old one gone woody and round.
    pub thick: f32,
}

impl Pad {
    /// A green pad standing straight up in the middle of its cell, for the
    /// struct-update syntax the shapes are written in.
    pub const UPRIGHT: Pad =
        Pad { thin_x: false, along: 8.0, depth: 8.0, foot: 0.0, width: 6.0, height: 8.0, lean: 0.0, tilt: 0.0, thick: PAD_THICKNESS };
}

/// How thick a pad is: two sixteenths. A real pad is a thumb thick on a leaf
/// a span long; one sixteenth would be a card.
pub const PAD_THICKNESS: f32 = 2.0;

/// Where up a pad it is widest, as a share of its height: **above the
/// middle**, so a pad is a paddle -- narrow at the joint it grows from, wide
/// and round at the top -- and not an egg on its end. The first drawing was
/// an ellipse, and a fan of ellipses read as a heap of leaves.
const WIDEST_AT: f32 = 0.62;

impl Pad {
    /// Where the middle of row `r` stands along the pad's width.
    fn middle_of(&self, r: f32) -> f32 {
        self.along + (self.lean * (r + 0.5) / self.height).round()
    }

    /// The top of the pad, and the middle of its top row: where the flowers
    /// and the fruit stand on its rim.
    pub fn rim(&self) -> (f32, f32) {
        (self.foot + self.height, self.middle_of(self.height - 1.0))
    }

    /// The pad as boxes, a row of texels at a time, with rows of the same
    /// extent run together.
    ///
    /// **A paddle of whole texels.** Row `r`'s half-width follows an oval
    /// whose widest row is [`WIDEST_AT`] up, rounded to a whole texel and
    /// never under one: the joint it grows from is two texels wide, the
    /// round top it flowers from four.
    pub fn rows(&self) -> Vec<([f32; 3], [f32; 3])> {
        let mut spans: Vec<(f32, f32, f32, f32, f32)> = Vec::new(); // (y0, y1, lo, hi, depth)
        let rows = self.height as i32;
        for r in 0..rows {
            let t = (r as f32 + 0.5) / self.height;
            let u = if t < WIDEST_AT { (t - WIDEST_AT) / WIDEST_AT } else { (t - WIDEST_AT) / (1.0 - WIDEST_AT) };
            let half = (self.width / 2.0 * (1.0 - u * u).max(0.0).sqrt()).round().max(1.0);
            let middle = self.middle_of(r as f32);
            let (lo, hi) = (middle - half, middle + half);
            let y = self.foot + r as f32;
            let depth = self.depth + (self.tilt * (r as f32 + 0.5) / self.height).round();
            match spans.last_mut() {
                Some(last) if last.2 == lo && last.3 == hi && last.4 == depth && last.1 == y => last.1 = y + 1.0,
                _ => spans.push((y, y + 1.0, lo, hi, depth)),
            }
        }
        spans
            .into_iter()
            .map(|(y0, y1, lo, hi, depth)| {
                let d0 = depth - (self.thick / 2.0).floor();
                let d1 = d0 + self.thick;
                if self.thin_x {
                    ([d0, y0, lo], [d1, y1, hi])
                } else {
                    ([lo, y0, d0], [hi, y1, d1])
                }
            })
            .collect()
    }
}

/// How tall the woody stem a grown clump stands on is, in sixteenths.
pub const TRUNK: f32 = 3.0;

/// How far over the top of its cell a clump may stand, in sixteenths: the
/// fan of a grown clump and the fruit on its rims. **A clump is a plant, not
/// a block**: held inside sixteen texels, a fan of paddles on a stem was a
/// fist of stubs, and nothing can stand on a clump but another clump
/// (`types::has_full_top`), which is drawn knowing it (`crowned`). The box a
/// body meets and a ray stops at stays inside the cell ([`body`]).
pub const OVER_THE_TOP: f32 = 4.0;

/// The pads of a clump at `stage`, as they stand before the cell turns them.
///
/// **A fan of paddles on a stem**, as a prickly pear grows: the first pad
/// stands in the middle of the cell on its narrow end -- on the sand for a
/// young clump, on a short stem for a grown one ([`TRUNK`]) -- and each pad after it grows out of the first one's round
/// top by its own narrow end, turned to it and leaning away, so the clump is
/// wider at the top than at its foot. **Joined at an edge, never through**:
/// a pad grown through another shares the level faces of their rows, and two
/// faces in one plane looking the same way are two surfaces the depth buffer
/// cannot tell apart (`model_overlap` counted them on the first drawing).
///
/// What stands on a clump stands on the middle of its cell's top, which the
/// second pad's rim reaches the edge of in every turn: the foot of the clump
/// above and the rim under it meet edge to edge.
pub fn pads(stage: Stage) -> Vec<Pad> {
    let lean = 2.0;
    let mut pads = Vec::with_capacity(3);
    let grown = matches!(stage, Stage::Grown | Stage::Flowering | Stage::Fruiting);
    let base = if grown { TRUNK } else { 0.0 };
    let upper = 6.0;
    // A cutting is the pad that was cut off a clump; the clump's first pad
    // is the one that has thickened into the stem's.
    pads.push(if stage == Stage::Cutting {
        Pad { width: 5.0, ..Pad::UPRIGHT }
    } else {
        Pad { foot: base, ..Pad::UPRIGHT }
    });
    if stage.pads() >= 2 {
        // Off the west half of the first pad's top, turned square to it and
        // fanning north.
        pads.push(Pad { thin_x: true, depth: 6.0, foot: base + 8.0, width: 5.0, height: upper, lean: -lean, ..Pad::UPRIGHT });
    }
    if stage.pads() >= 3 {
        // Off the east half, a texel in front of the first pad's plane --
        // a clump's pads are never all in one plane -- fanning east.
        pads.push(Pad { along: 10.0, depth: 9.0, foot: base + 8.0, width: 5.0, height: upper, lean, ..Pad::UPRIGHT });
    }
    pads
}

/// How many quarter turns this cell's clump stands at: the cell's own, for
/// ever, so a clump keeps its pads where they were as it grows.
#[inline]
pub fn turn_of(cell: (i32, i32, i32)) -> u32 {
    let mut h = (cell.0 as u32).wrapping_mul(0x9E37_79B1)
        ^ (cell.1 as u32).wrapping_mul(0x85EB_CA77)
        ^ (cell.2 as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h % 4
}

/// A point turned `quarters` quarter turns about the cell's upright middle,
/// the way `mesh::push_box` turns one: anticlockwise from north, in
/// sixteenths.
fn turned(x: f32, z: f32, quarters: u32) -> (f32, f32) {
    let (cx, cz) = (x - 8.0, z - 8.0);
    let (rx, rz) = match quarters % 4 {
        1 => (cz, -cx),
        2 => (-cx, -cz),
        3 => (-cz, cx),
        _ => (cx, cz),
    };
    (rx + 8.0, rz + 8.0)
}

/// A box turned about the middle of the cell, still a box.
fn turn_box(from: [f32; 3], to: [f32; 3], quarters: u32) -> ([f32; 3], [f32; 3]) {
    let (ax, az) = turned(from[0], from[2], quarters);
    let (bx, bz) = turned(to[0], to[2], quarters);
    ([ax.min(bx), from[1], az.min(bz)], [ax.max(bx), to[1], az.max(bz)])
}

/// How many fruit, or flowers, stand on each rim that bears: two, side by
/// side along it, like knuckles.
const ON_A_RIM: usize = 2;

/// One box of a fruit or a flower, as spans from the middle of where it
/// stands on a rim -- along the rim, up, across the pad -- and what it is.
type RimBox = ([f32; 2], [f32; 2], [f32; 2], Matter);

/// Every box of the clump in `id` at `cell`, turned the cell's way: its stem,
/// its pads, and the flowers or the fruit along the rims of the pads that
/// grew out of the first. What the mesher draws and every other reader of the
/// shape measures. `rooted`: the clump stands on the ground, not on another
/// clump; `crowned`: another clump stands on it.
///
/// **A flower is a green ovary under a yellow cup; a fruit is a barrel two
/// texels across and three tall**, standing on the rim with its foot on the
/// pad's top row, two to a rim. A crowned clump carries none: its rims are
/// under the clump above, where a fruit would stand in its pads.
pub fn pieces(id: BlockId, cell: (i32, i32, i32), rooted: bool, crowned: bool) -> Vec<Piece> {
    let Some(stage) = stage(id) else {
        return Vec::new();
    };
    let quarters = turn_of(cell);
    let pads = pads(stage);
    let mut out = Vec::new();
    let mut put = |from: [f32; 3], to: [f32; 3], matter: Matter| {
        let (from, to) = turn_box(from, to, quarters);
        out.push(Piece { from, to, matter });
    };
    // **The stem: bark on the ground, a green joint on another clump.** A
    // grown clump stands on its oldest pad gone woody; one grown on the rim
    // of the clump under it stands on a joint as tall, so its foot meets
    // that rim (which reaches over the top of its cell to it) -- shorter,
    // and a stand of three was three clumps with a gap between each.
    if pads[0].foot > 0.0 {
        put([7.0, 0.0, 7.0], [9.0, pads[0].foot, 9.0], if rooted { Matter::Bark } else { Matter::Pad });
    }
    for pad in &pads {
        for (from, to) in pad.rows() {
            put(from, to, Matter::Pad);
        }
    }
    let on_rims = match stage {
        Stage::Flowering => Some(Matter::Flower),
        Stage::Fruiting => Some(Matter::Fruit),
        _ => None,
    };
    if let Some(matter) = on_rims {
        for pad in pads.iter().skip(1).filter(|_| !crowned) {
            let (top, middle) = pad.rim();
            for k in 0..ON_A_RIM {
                // Two texels each, a texel apart across the rim's middle:
                // side by side with no gap, two fruit read as one red slab
                // four wide from the front -- the coordinator's "flat
                // squares".
                let a0 = middle - 2.0 + 3.0 * k as f32;
                let c = pad.depth;
                // (along, up, across) boxes of one fruit or one flower.
                let boxes: &[RimBox] = match matter {
                    Matter::Fruit => &[([0.0, 2.0], [0.0, 3.0], [-1.0, 1.0], Matter::Fruit)],
                    _ => &[
                        ([0.0, 2.0], [0.0, 1.0], [-1.0, 1.0], Matter::Pad),
                        ([0.0, 2.0], [1.0, 3.0], [-2.0, 2.0], Matter::Flower),
                    ],
                };
                for &(along, up, across, what) in boxes {
                    let (a, b) = (a0 + along[0], a0 + along[1]);
                    let (y0, y1) = (top + up[0], top + up[1]);
                    let (d0, d1) = (c + across[0], c + across[1]);
                    let (from, to) = if pad.thin_x { ([d0, y0, a], [d1, y1, b]) } else { ([a, y0, d0], [b, y1, d1]) };
                    put(from, to, what);
                }
            }
        }
    }
    out
}

// ---- the crown of a tree ----
//
// **A tree's crown is one cell's drawing, and it is big.** The first tree
// (round one) was right-angled limbs of wood with a fan of three pads on each
// tip, and it read as a candelabra: "rectilinear T-forks at right angles,
// thin one-pad sprigs at the tips". A real tree opuntia's limbs *are* pads --
// chains of them gone woody from the bottom up -- leaving the trunk at thirty
// to sixty degrees, each segment set a little differently, ending in fans of
// green paddles in every plane, the whole a rounded pale mass wider than the
// trunk. None of that fits the grid of cells limbs are built in: a limb of
// cells goes straight out or straight up. So the clump on top of the trunk
// draws the crown -- limbs of segments, fans and all -- the way a palm's top
// piece draws its fronds, sized by the trunk under it ([`crown_size`]); the
// trunk stays pieces of wood, which is what is felled, walked into and grown.
//
// Rejected: *limbs of pad cells*, each segment a clump standing on the last
// -- a clump stands on the cell straight under it (`types::can_grow_on`), so
// a chain of them is a column; and *more limb pieces*, the candelabra again.
//
// **Every pad of the crown is laid where nothing already is.** A crown of
// thirty pads in five planes crosses itself everywhere it is laid by rule, and
// two boxes through each other share the level faces of their rows -- the
// shimmer `model_overlap` exists to catch. So the candidates are laid in order
// (limbs, then their fans, then the pads along them) and a candidate any of
// whose boxes would pass through one already laid is left out, whole -- a
// limb stops at its last segment that fitted. Deterministic, so a crown is
// the same crown every time it is meshed; boxes that only touch are kept,
// because touching is how a pad grows on another (`mesh::BITE` buries the
// pair of faces between them).

/// How big a tree's crown is drawn, 0 to 4, from the width of the trunk's
/// top piece under it: the young tree's thin stem carries a shrub's fan, the
/// grown tree a crown three cells across, the old giant one of five. Read off
/// the wood because the crown is a clump like any other; what it stands on is
/// all that says whose crown it is (`tree_cells` sizes each stage's top).
pub fn crown_size(trunk_top: BlockId) -> Option<u8> {
    let width = crate::types::branch_width(trunk_top)?;
    (crate::types::piece_log(trunk_top) == Some(crate::types::BLOCK_CACTUS_LOG)).then_some(match width {
        0..=6 => 0,
        7..=8 => 1,
        9..=10 => 2,
        11..=12 => 3,
        _ => 4,
    })
}

/// How far a crown's drawing may reach past the sides of its cell, and over
/// its top, in sixteenths: the giant's, with room. Only the drawing -- the
/// crown's body and aim are its clump's ([`body`]), and the generator keeps
/// trees apart (`worldgen::opuntias`), so the reach is into air.
pub const CROWN_SIDE: f32 = 48.0;
/// See [`CROWN_SIDE`].
pub const CROWN_TOP: f32 = 64.0;

/// What a crown of each size is made of: (limbs, segments a limb, a
/// segment's rise, pads in a fan, pads along a limb, tiers of pads on pads).
type Crown = (usize, usize, f32, usize, usize, usize);
const CROWNS: [Crown; 5] =
    [(0, 0, 0.0, 4, 0, 1), (2, 1, 7.0, 3, 0, 2), (3, 2, 7.0, 4, 1, 2), (4, 2, 8.0, 5, 2, 3), (5, 3, 8.0, 5, 2, 3)];

/// The ways a pad that would pass through one already laid is moved before
/// it is given up: up a texel, out of its plane a texel or two either way.
/// **The deterministic offset** -- a crown is dense because a pad that does
/// not fit where the rule put it is tried a texel off, and the same pad lands
/// the same place on every mesh.
const NUDGES: [(f32, f32); 8] = [(0.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (0.0, 2.0), (0.0, -2.0), (1.0, 1.0), (1.0, -1.0)];

/// A small hash for a crown's own rolls.
fn roll(cell: (i32, i32, i32), salt: u32) -> u32 {
    let mut h = (cell.0 as u32).wrapping_mul(0x27D4_EB2D)
        ^ (cell.1 as u32).wrapping_mul(0x1656_67B1)
        ^ (cell.2 as u32).wrapping_mul(0x9E37_79B1)
        ^ salt.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 13;
    h
}

/// A pad grown out from `foot` toward `(dx, dz)` (a unit direction), rising
/// `rise` and going `out` across, in whichever plane holds most of that
/// direction -- so the lean is mostly in the pad's own plane, a paddle seen
/// from the side, and the rest of it is its tilt.
fn grown_toward(foot: [f32; 3], (dx, dz): (f32, f32), rise: f32, out: f32, width: f32, thick: f32) -> Pad {
    let thin_x = dz.abs() > dx.abs();
    let (along, depth, lean, tilt) = if thin_x {
        (foot[2], foot[0], dz * out, dx * out)
    } else {
        (foot[0], foot[2], dx * out, dz * out)
    };
    Pad {
        thin_x,
        along: along.round(),
        depth: depth.round(),
        foot: foot[1].round(),
        width,
        height: rise,
        lean: lean.round(),
        tilt: tilt.round(),
        thick,
    }
}

/// Where the middle of a pad's top row stands, in the cell's frame.
fn top_of(pad: &Pad) -> [f32; 3] {
    let (y, along) = pad.rim();
    let depth = pad.depth + (pad.tilt * (pad.height - 0.5) / pad.height).round();
    if pad.thin_x {
        [depth, y, along]
    } else {
        [along, y, depth]
    }
}

/// Every box of a tree's crown of size `size` (see [`crown_size`]) on the
/// clump in `id` at `cell`: woody limbs of segments, fans of pads at their
/// ends and along them, and the clump's flowers or fruit on the rims of the
/// highest pads. See the section note for how it keeps from shimmering.
pub fn crown_pieces(id: BlockId, cell: (i32, i32, i32), size: u8) -> Vec<Piece> {
    let Some(stage) = stage(id) else {
        return Vec::new();
    };
    let (limbs, segments, rise, fan, along_limb, tiers) = CROWNS[usize::from(size.min(4))];
    let mut laid: Vec<Piece> = Vec::new();
    let through = |laid: &[Piece], from: [f32; 3], to: [f32; 3]| {
        laid.iter().any(|p| (0..3).all(|k| p.from[k].max(from[k]) < p.to[k].min(to[k])))
    };
    let inside = |from: [f32; 3], to: [f32; 3]| {
        from[1] >= 0.0
            && to[1] <= 16.0 + CROWN_TOP
            && [0, 2].iter().all(|&k| from[k] >= -CROWN_SIDE && to[k] <= 16.0 + CROWN_SIDE)
    };
    // Lays a pad where it first fits of its nudges (`NUDGES`), and says
    // where, if anywhere.
    let lay = |laid: &mut Vec<Piece>, pad: &Pad, matter: Matter| -> Option<Pad> {
        for (up, aside) in NUDGES {
            let pad = Pad { foot: pad.foot + up, depth: pad.depth + aside, ..*pad };
            let rows = pad.rows();
            if rows.iter().all(|&(from, to)| inside(from, to) && !through(laid, from, to)) {
                laid.extend(rows.into_iter().map(|(from, to)| Piece { from, to, matter }));
                return Some(pad);
            }
        }
        None
    };
    let mut bearing: Vec<Pad> = Vec::new();
    let fan_at = |laid: &mut Vec<Piece>, bearing: &mut Vec<Pad>, end: [f32; 3], heading: f32, salt: u32| {
        // A fan: pads in a ring round the end, each leaning out from it in
        // its own direction and its own plane, the first ones up the middle.
        for k in 0..fan {
            let r = roll(cell, salt.wrapping_add(k as u32));
            let angle = heading + (k as f32 - (fan as f32 - 1.0) / 2.0) * 0.9 + (r % 7) as f32 * 0.05;
            let (dx, dz) = (angle.cos(), angle.sin());
            let spread = if k == 0 { 1.0 } else { 3.0 };
            let foot = [end[0] + dx * spread, end[1], end[2] + dz * spread];
            // Paddles eight wide: wider ones fit fewer to a fan (each must
            // find air of its own), and the crown came out thinner.
            let height = 8.0 + (r >> 4 & 1) as f32;
            // Drooping: the outer pads lean out further over the same height.
            let out = 4.0 + (k % 3) as f32 * 1.5;
            let Some(mut pad) = lay(laid, &grown_toward(foot, (dx, dz), height, out, 8.0, PAD_THICKNESS), Matter::Pad) else {
                continue;
            };
            bearing.push(pad);
            // ...and pads on its rim, a tier at a time, each leaning further
            // out: the rounded mass a crown is, not a ring of single leaves.
            for tier in 1..tiers {
                let turn = angle + if (r >> (6 + tier)) & 1 == 0 { 0.5 } else { -0.5 };
                let child = grown_toward(top_of(&pad), (turn.cos(), turn.sin()), 7.0, 4.0 + tier as f32, 7.0, PAD_THICKNESS);
                match lay(laid, &child, Matter::Pad) {
                    Some(laid_child) => {
                        bearing.push(laid_child);
                        pad = laid_child;
                    }
                    None => break,
                }
            }
        }
    };
    if limbs == 0 {
        fan_at(&mut laid, &mut bearing, [8.0, 0.0, 8.0], roll(cell, 1) as f32, 10);
    }
    for i in 0..limbs {
        let r = roll(cell, 100 + i as u32);
        let heading = (i as f32 + 0.5) / limbs as f32 * std::f32::consts::TAU + (r % 9) as f32 * 0.06;
        let mut end = [8.0 + 3.0 * heading.cos(), 0.0, 8.0 + 3.0 * heading.sin()];
        let mut grew = 0;
        for s in 0..segments {
            // Thirty to sixty degrees off the vertical, each segment set a
            // little differently from the one under it, and the lower ones
            // woody: round, thick and barked.
            let lean = 0.6 + ((r >> (4 + s)) % 5) as f32 * 0.12;
            let turn = heading + ((r >> (8 + s)) % 3) as f32 * 0.15 - 0.15;
            let (dx, dz) = (turn.cos(), turn.sin());
            let woody = s + 1 < segments || segments == 1;
            let (width, thick, matter) = if woody { (5.0, 4.0, Matter::Bark) } else { (6.0, PAD_THICKNESS, Matter::Pad) };
            let Some(pad) = lay(&mut laid, &grown_toward(end, (dx, dz), rise, rise * lean, width, thick), matter) else {
                break;
            };
            end = top_of(&pad);
            grew += 1;
            // A pad along the upper limb, out to its side.
            if s + 1 == segments && along_limb > 0 {
                for side in [1.0f32, -1.0].iter().take(along_limb) {
                    let side_angle = heading + side * 1.4;
                    let mid = [end[0] - dx * 2.0, end[1] - rise / 2.0, end[2] - dz * 2.0];
                    let pad = grown_toward(mid, (side_angle.cos(), side_angle.sin()), 6.0, 3.0, 6.0, PAD_THICKNESS);
                    if let Some(pad) = lay(&mut laid, &pad, Matter::Pad) {
                        bearing.push(pad);
                    }
                }
            }
        }
        if grew > 0 {
            fan_at(&mut laid, &mut bearing, end, heading, 200 + 16 * i as u32);
        }
    }
    // The flowers and the fruit, on the highest rims: as many as the clump
    // carries (`FRUIT_ON_A_CLUMP`), two to a rim.
    let on_rims = match stage {
        Stage::Flowering => Some(Matter::Flower),
        Stage::Fruiting => Some(Matter::Fruit),
        _ => None,
    };
    if let Some(matter) = on_rims {
        bearing.sort_by(|a, b| (b.foot + b.height).total_cmp(&(a.foot + a.height)));
        let mut left = usize::from(FRUIT_ON_A_CLUMP);
        for pad in &bearing {
            if left == 0 {
                break;
            }
            let (top, middle) = pad.rim();
            let c = pad.depth + (pad.tilt * (pad.height - 0.5) / pad.height).round();
            for k in 0..ON_A_RIM {
                if left == 0 {
                    break;
                }
                let a0 = middle - 2.0 + 3.0 * k as f32;
                let boxes: &[RimBox] = match matter {
                    Matter::Fruit => &[([0.0, 2.0], [0.0, 3.0], [-1.0, 1.0], Matter::Fruit)],
                    _ => &[([0.0, 2.0], [0.0, 1.0], [-1.0, 1.0], Matter::Pad), ([0.0, 2.0], [1.0, 3.0], [-2.0, 2.0], Matter::Flower)],
                };
                let placed: Vec<Piece> = boxes
                    .iter()
                    .map(|&(along, up, across, what)| {
                        let (a, b) = (a0 + along[0], a0 + along[1]);
                        let (y0, y1) = (top + up[0], top + up[1]);
                        let (d0, d1) = (c + across[0], c + across[1]);
                        let (from, to) = if pad.thin_x { ([d0, y0, a], [d1, y1, b]) } else { ([a, y0, d0], [b, y1, d1]) };
                        Piece { from, to, matter: what }
                    })
                    .collect();
                if placed.iter().all(|p| inside(p.from, p.to) && !through(&laid, p.from, p.to)) {
                    laid.extend(placed);
                    left -= 1;
                }
            }
        }
    }
    laid
}

/// The box round a clump, in cells from the corner of its cell: what a body
/// walks into and what the crosshair stops at. Its stem and pads only -- a
/// flower is not something to bump into -- and inside its own cell: the fan
/// over the top of it is in neither (`OVER_THE_TOP`).
pub fn body(id: BlockId, cell: (i32, i32, i32)) -> ([f32; 3], [f32; 3]) {
    let mut lo = [16.0f32; 3];
    let mut hi = [0.0f32; 3];
    for piece in pieces(id, cell, true, false) {
        if !matches!(piece.matter, Matter::Pad | Matter::Bark) {
            continue;
        }
        lo = std::array::from_fn(|k| lo[k].min(piece.from[k]));
        hi = std::array::from_fn(|k| hi[k].max(piece.to[k]).min(16.0));
    }
    if lo[0] > hi[0] {
        return ([0.0; 3], [1.0; 3]);
    }
    (lo.map(|v| v / 16.0), hi.map(|v| v / 16.0))
}

/// **What a crown is aimed at and walked into**, which is its pads and its
/// limbs and not the clump it is drawn by.
///
/// "Дать возможность ломать листву (пады), а не какой-то призрачный блок на
/// верхушке": the crown is one cell's drawing three cells across, and the
/// cell's own box was [`body`] -- the box round a *shrub's* fan, which a
/// crowned clump does not draw. So the crosshair stopped on a box of air in
/// the middle of the crown and went through every pad round it, and the top
/// of a tree had an invisible block in it. Now a crowned clump is its crown's
/// pieces to the ray (`geometry::crown_entry`, and `physics::raycast` looks
/// for crowns round the cells it walks), and the knot on its trunk is what a
/// body meets and the crosshair outlines ([`crown_body`]). This is the box
/// round the whole crown, for whoever needs to know how far it reaches.
///
/// Rejected: **the crown's pads as cells of their own** -- the "limbs of pad
/// cells" the crown's note turns down, a column of clumps; and **the box
/// round the whole crown as the target** -- a ray through the air between two
/// limbs would cut the tree down.
pub fn crown_extent(id: BlockId, cell: (i32, i32, i32), size: u8) -> Option<([f32; 3], [f32; 3])> {
    let pieces = crown_pieces(id, cell, size);
    let first = pieces.first()?;
    let (mut lo, mut hi) = (first.from, first.to);
    for piece in &pieces {
        lo = std::array::from_fn(|k| lo[k].min(piece.from[k]));
        hi = std::array::from_fn(|k| hi[k].max(piece.to[k]));
    }
    Some((lo.map(|v| v / 16.0), hi.map(|v| v / 16.0)))
}

/// The pieces of a crown in cells from the corner of its clump's cell, each
/// as a box: what [`crown_extent`]'s note says a ray meets.
pub fn crown_boxes(id: BlockId, cell: (i32, i32, i32), size: u8) -> impl Iterator<Item = ([f32; 3], [f32; 3])> {
    crown_pieces(id, cell, size).into_iter().map(|p| (p.from.map(|v| v / 16.0), p.to.map(|v| v / 16.0)))
}

/// What a body meets in a crowned clump's own cell, and what the crosshair
/// outlines there: the knot where the limbs leave the trunk -- the trunk's
/// top piece carried on, as wide as it is, half the cell up. `None` if
/// `trunk_top` carries no crown.
///
/// **Read off the trunk and not off the crown's pieces**, because the crown's
/// shape is hashed from its world cell (`turn_of`, the crown's rolls) and the
/// collider asks in a frame round the player (`physics::Local`): a box worked
/// out from the pieces there would have been a different crown's. The limbs
/// always leave from the middle, on the trunk, whatever the crown is.
pub fn crown_body(trunk_top: BlockId) -> Option<([f32; 3], [f32; 3])> {
    crown_size(trunk_top)?;
    let width = f32::from(crate::types::branch_width(trunk_top)?) / 16.0;
    let (lo, hi) = (0.5 - width / 2.0, 0.5 + width / 2.0);
    Some(([lo, 0.0, lo], [hi, 0.5, hi]))
}

/// The farthest cell from its clump's that a crown's pieces stand in,
/// sideways either way and up ([`CROWN_SIDE`], [`CROWN_TOP`]): what a ray
/// has to look round itself for (`physics::raycast`).
pub const CROWN_REACH_CELLS: (i32, i32) = ((CROWN_SIDE / 16.0) as i32, (CROWN_TOP / 16.0) as i32);

// ---- the tree ----
//
// **An old prickly pear is a tree** ("опунция -- дерево с ветвями"): a woody
// trunk a few cells tall that splits into limbs, the limbs' ends carrying the
// fans of pads, the way *Opuntia ficus-indica* stands in an old garden and
// *O. echios* on the Galapagos. Three ways to build it were weighed:
//
// * *A taller clump model* -- the shrub drawn bigger. One cell is sixteen
//   texels; a tree three cells tall with a trunk is not a drawing of a cell.
// * *A tree system of its own.* Growth, felling, the collider, the crown that
//   falls with its wood, the generator's border padding: every one already
//   exists for the oak, and a second copy would be a second set of bugs.
// * **The trees of branches (chosen).** The trunk and the limbs are pieces of
//   branch in a bark of their own (`types::OWN_BARK`, `BLOCK_CACTUS_TWIG`,
//   `BLOCK_CACTUS_BOUGH`), so they taper, are walked into, grow and fall by
//   the rules every tree here keeps (`branch`, `worldgen::tree_stage_cells`,
//   the server's `felling`). The crown is clumps of pads -- the shrub's own
//   cell, a grown `BLOCK_CACTUS` -- standing on the ends of the limbs as a
//   clump stands on the one under it (`types::can_grow_on`), so a limb cut
//   takes its pads down with it, and the pads flower and fruit on the
//   shrub's clock.
//
// **The life**: a pad planted grows into a shrub (`Stage`); a shrub left on
// the sand lifts onto a stem of wood (`lift`, the server's growth); the stem
// grows a stage at a time, on the young tree's clock and only in warm air,
// into a stout trunk two or three cells tall under a crown of woody limbs and
// fans of pads ([`crown_pieces`]), after which it is grown. The generator
// also plants old giants ([`GIANT`]) -- four cells of trunk under the largest
// crown -- which nothing grows into: a landmark is found, not farmed.

/// One cell of a tree: an offset from the ground under its root, and what
/// stands there.
pub type TreeCell = ((i32, i32, i32), BlockId);

/// The stage of an old giant, past the last a tree grows into
/// (`worldgen::TREE_STAGES`): only the generator plants one.
pub const GIANT: u8 = 4;

/// A piece of the prickly pear's wood this many sixteenths across.
fn wood(width16: u8) -> BlockId {
    crate::types::piece_in(crate::types::BLOCK_CACTUS_LOG, width16)
}

/// Every cell of a prickly pear tree at `stage`, crown first and wood after,
/// or `None` past the last; `variant` is the column's young-tree roll
/// (`worldgen::young_tree_variant`). `rise`, the ground round the root, is
/// asked for every tree's sake and not needed here: a prickly pear's limbs
/// are drawn by its crown ([`crown_pieces`]), not grown as cells over air.
///
/// **A trunk of wood and one clump on it**, the clump drawing the crown at
/// the size the trunk's top says (`crown_size`):
///
/// * **0**, a shrub lifted onto a stem: one piece six across.
/// * **1**, two pieces on a foot of eight -- a young plant, its first limbs.
/// * **2**, two on a foot of ten, a crown two cells across.
/// * **3**, the tree: two or three pieces on a foot of fourteen, over
///   `worldgen::GROWN_FOOT` so the server knows it is grown.
/// * [`GIANT`]: four on a foot of sixteen -- stout to the ground -- under a
///   crown of five limbs.
///
/// **Stout at the foot**: an old opuntia's trunk is as thick as the crown is
/// heavy, and the first tree's tapering pole read as a perforated log.
pub fn tree_cells(stage: u8, variant: u32, rise: impl Fn(i32, i32) -> i32) -> Option<Vec<TreeCell>> {
    let _ = rise;
    let stem: &[u8] = match stage {
        0 => &[6],
        1 => &[8, 8],
        2 => &[10, 10],
        3 if variant.is_multiple_of(2) => &[14, 12],
        3 => &[14, 12, 12],
        GIANT => &[16, 16, 14, 14],
        _ => return None,
    };
    let mut cells: Vec<TreeCell> = vec![((0, stem.len() as i32 + 1, 0), at_stage(Stage::Grown))];
    for (i, &width) in stem.iter().enumerate() {
        cells.push(((0, i as i32 + 1, 0), wood(width)));
    }
    Some(cells)
}

/// Whether this clump may lift onto a stem -- the tree's stage 0, rooted
/// where the shrub stood. Only a bare grown clump: one in flower or fruit
/// keeps its season, and a cutting is not a shrub yet.
#[inline]
pub fn lifts(id: BlockId) -> bool {
    stage(id) == Some(Stage::Grown)
}

#[cfg(test)]
mod tests {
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
}
