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
        let mut spans: Vec<(f32, f32, f32, f32)> = Vec::new(); // (y0, y1, lo, hi)
        let rows = self.height as i32;
        for r in 0..rows {
            let t = (r as f32 + 0.5) / self.height;
            let u = if t < WIDEST_AT { (t - WIDEST_AT) / WIDEST_AT } else { (t - WIDEST_AT) / (1.0 - WIDEST_AT) };
            let half = (self.width / 2.0 * (1.0 - u * u).max(0.0).sqrt()).round().max(1.0);
            let middle = self.middle_of(r as f32);
            let (lo, hi) = (middle - half, middle + half);
            let y = self.foot + r as f32;
            match spans.last_mut() {
                Some(last) if last.2 == lo && last.3 == hi && last.1 == y => last.1 = y + 1.0,
                _ => spans.push((y, y + 1.0, lo, hi)),
            }
        }
        let (d0, d1) = (self.depth - PAD_THICKNESS / 2.0, self.depth + PAD_THICKNESS / 2.0);
        spans
            .into_iter()
            .map(|(y0, y1, lo, hi)| {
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
    let mut pads = Vec::with_capacity(3);
    let grown = matches!(stage, Stage::Grown | Stage::Flowering | Stage::Fruiting);
    let base = if grown { TRUNK } else { 0.0 };
    // A cutting is the pad that was cut off a clump; the clump's first pad
    // is the one that has thickened into the stem's.
    pads.push(if stage == Stage::Cutting {
        Pad { thin_x: false, along: 8.0, depth: 8.0, foot: 0.0, width: 5.0, height: 8.0, lean: 0.0 }
    } else {
        Pad { thin_x: false, along: 8.0, depth: 8.0, foot: base, width: 6.0, height: 8.0, lean: 0.0 }
    });
    if stage.pads() >= 2 {
        // Off the west half of the first pad's top, turned square to it and
        // fanning north.
        pads.push(Pad { thin_x: true, along: 8.0, depth: 6.0, foot: base + 8.0, width: 5.0, height: 6.0, lean: -2.0 });
    }
    if stage.pads() >= 3 {
        // Off the east half, a texel in front of the first pad's plane --
        // a clump's pads are never all in one plane -- fanning east.
        pads.push(Pad { thin_x: false, along: 10.0, depth: 9.0, foot: base + 8.0, width: 5.0, height: 6.0, lean: 2.0 });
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
                // Two texels each, side by side across the rim's middle.
                let a0 = middle - 2.0 + 2.0 * k as f32;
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

#[cfg(test)]
mod tests {
    use super::*;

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
                    for p in pieces(at_stage(s), cell, rooted, crowned) {
                        for (k, (from, to)) in p.from.into_iter().zip(p.to).enumerate() {
                            let ceiling = if k == 1 { 16.0 + OVER_THE_TOP } else { 16.0 };
                            assert!(from.fract() == 0.0 && to.fract() == 0.0, "{s:?} {p:?} off the grid");
                            assert!(from >= 0.0 && to <= ceiling, "{s:?} {p:?} out of its cell");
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
                let ps = pieces(at_stage(s), (5, 9, -4), rooted, crowned);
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
}
