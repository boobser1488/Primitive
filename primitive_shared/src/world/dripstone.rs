//! Stalagmites and stalactites: what dripping water leaves in a cave, and
//! the one thing it does to a player.
//!
//! ## What they are for
//!
//! A cave was rock, air, and what lies on the floor. Dripstone is the
//! first thing in one that says *which* cave this is: it grows only out of
//! the rock water dissolves ([`forms_in`]) and only where the water comes
//! down through it, so a roof hung with columns is limestone country under
//! a wet sky -- and now that the deep rock is laid in beds
//! (`worldgen::bedded_rock`), it is also a depth. A granite chamber is
//! bare, and that is information a player can walk back to.
//!
//! **What they do is cut a falling body.** A drop onto the point of a
//! stalagmite is a cut in the leg (`SPIKE_FROM_BLOCKS`, and the survival
//! pass on the server), on top of whatever the fall itself costs -- and a
//! cut bleeds until it is bandaged. So the floor of a chamber is a thing to
//! look at before jumping into it: a shaft that opens over a bare floor is
//! a drop, and one that opens over a field of spikes is a climb, or a
//! bandage in the pack. That is a decision and not a number, which is the
//! rule every block here answers to.
//!
//! **And they are lime** -- the one use that was put down when the game had
//! no lime and is taken now that it has (`types::BLOCK_QUICKLIME`, the kiln's
//! "burn limestone"). A snapped-off spike is calcite ([`CALCITE_PER_PIECE`]),
//! the purest carbonate a stone-age player can lay hands on: a kiln burns a
//! piece of it to three of quicklime where a block of limestone gives two --
//! not because a spike holds more lime than a block, but because it comes
//! off clean in a hand's second, where the block wants a pick and goes into
//! the kiln with the clay and sand of its bed in it. So a cave is a reason
//! to go underground before there is ore to go for -- and a hand that snaps
//! the spikes off a chamber floor has also cleared the floor it might fall on.
//! That is the trade: the lime is the spikes, and a cave stripped for the
//! kiln is a cave that no longer cuts.
//!
//! Two other uses were weighed and put down:
//!
//! * *Drinking water: a jug under a stalactite fills.* The honest version
//!   needs a dripping tick, a vessel that fills in place and a reason a
//!   player underground has no water -- three systems for a cave that is
//!   already a short walk from a river.
//! * *A stalactite that falls on whoever breaks the floor under it.* Unfair
//!   in the way that teaches nothing: the roof is dark, the trigger is
//!   something the player cannot see, and the lesson is "caves kill you at
//!   random".
//!
//! Calcite rather than a pebble: the pebble was rubble and nothing else, and
//! a calcite piece is not a quarry either -- it builds nothing, it is not a
//! stone to knap, and it goes into the kiln or nowhere.
//!
//! ## The forms a cave grows, in the variant
//!
//! A chamber of nothing but cones read as one idea repeated. What a wet
//! limestone cave actually has is half a dozen things the same water builds
//! at different rates and in different places, and each is a shape of an
//! existing id rather than an id of its own ([`Form`]): the rules that read
//! the *row* -- what holds it, what it drops, how long a hand takes -- are
//! the same calcite for all of them, and only the drawing and the box differ.
//! The ten-bit kind space is nearly full (1008 and up belong to mods), and
//! eight forms in the three variant bits of two ids cost nothing in it.
//!
//! * **Soda straws** ([`Form::Straws`]), a cluster of hollow tubes a
//!   sixteenth thick hanging from a roof: the first thing a drip builds, and
//!   the commonest thing in a wet chamber.
//! * **A curtain** ([`Form::Curtain`]), a thin wavy sheet hung along a crack
//!   in the roof, a cell at a time along the crack's own line, turned in the
//!   variant so a crack runs either way.
//! * **A massive column** ([`Form::Massive`], [`Form::Capital`]): twelve
//!   sixteenths through rather than the thin post, from floor to roof with a
//!   flared head where it meets the roof. The water of a very wet chamber
//!   over a very long time, and the one form a player has to walk round.
//! * **Flowstone** ([`Form::Flowstone`]): lobes of calcite like poured wax,
//!   a sheet on the floor a quarter of a block thick.
//! * **Rimstone dams** ([`Form::Rimstone`]), a gour: a low rim round a dished
//!   floor. **Dry**, and that is a decision and not an omission: a gour that
//!   holds water is a partial block with water in its cell, which is what
//!   `world::held` is for -- and the generator does not write the held layer,
//!   only the blocks. A gour drawn full of water that drained the moment the
//!   chunk loaded would be worse than one drawn dry.
//! * **Cave pearls** ([`Form::Pearls`]): smooth white balls lying in a gour,
//!   rare -- the find inside the find.
//!
//! And one thing that is not dripstone at all but is drawn like it:
//! **icicles** (`types::BLOCK_ICICLE`), the same hanging tiers in ice, grown by
//! the server in winter under the edges of roofs and overhangs and beside
//! falling water, and melted by the spring (the server's `icicles`). An id of
//! their own because every rule reading the row is different: ice holds from
//! any roof, drops nothing and melts.
//!
//! ## Why one id per direction and the size in the variant
//!
//! Which way it grows decides the support (`types::support_at`), the model's
//! orientation and whether it cuts: rules that read the row. How big it is
//! decides only the drawing and the box -- so the size is in the variant,
//! four steps, and a stalagmite of every size is one row in every table.
//!
//! ## A column is a stack of cells
//!
//! A spike is two to four cells now ([`column`]), rising from the floor
//! under a dripping roof and hanging over it, and now and then the two meet
//! into a pillar. Nothing in the drawing, the collider or the aim knows
//! that: each cell is a piece of dripstone of its own size, and a column is
//! the *arrangement* the generator lays them in and the support rule
//! ([`stands_on`]) lets stand. That is what kept a four-cell spike from
//! being a second block with a height in it -- a height would have had to be
//! in the id, in the mesher, in the collider and in `spike_under`, and every
//! one of them already works a cell at a time.

use crate::types::{
    block_kind, BlockId, BLOCK_BASALT, BLOCK_CHALK, BLOCK_DOLOMITE, BLOCK_GRANITE, BLOCK_ICICLE, BLOCK_LIMESTONE,
    BLOCK_MARBLE, BLOCK_SANDSTONE, BLOCK_STALACTITE, BLOCK_STALAGMITE, BLOCK_STONE, VARIANT_MASK, VARIANT_SHIFT,
};

/// How much calcite one piece of dripstone breaks into, of any form. One:
/// what a kiln makes of it is the kiln's row ("burn calcite"), and the
/// number a player weighs is that row's, not this one. See the module note.
pub const CALCITE_PER_PIECE: u8 = 1;

/// How many sizes a piece of dripstone comes in, the shaft included.
///
/// **Three tips and a shaft.** A spike taller than its cell is a stack of
/// cells, and every cell of it below the last has to be the *same* post or
/// the column reads as a row of little cones balanced on each other's
/// points. So the fourth size is not bigger than the third: it is the
/// straight length in the middle of a column, and [`SHAFT`] is what the
/// generator stacks under a tip.
pub const SIZES: u8 = 4;

/// How many variants a piece of dripstone uses, sizes and forms together:
/// all eight the three variant bits hold.
pub const VARIANTS: u8 = 8;

/// What a piece of dripstone is drawn as: the variant read back. See the
/// module note for what each form is and where the water builds it.
///
/// **Fixed numbers**, the sizes first and then four forms a kind: a saved
/// edit names them, and a form moved to another number is a gour turned
/// into a column in somebody's cave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// A tip of one of the three sizes, or the shaft a column is made of
    /// ([`SHAFT`]): the dripstone there was before the forms.
    Spike(u8),
    /// The straight length of a massive column: twelve sixteenths through.
    Massive,
    /// Lobes of calcite on the floor, like poured wax.
    Flowstone,
    /// A gour: a low rim round a dished floor, dry.
    Rimstone,
    /// A gour with cave pearls lying in it.
    Pearls,
    /// A cluster of soda straws hanging from the roof.
    Straws,
    /// A thin wavy sheet hung along a crack: along x, or along z when the
    /// flag is set.
    Curtain(bool),
    /// The flared head of a massive column, where it meets the roof.
    Capital,
}

impl Form {
    /// Every form, the spikes included, for the tests and the drawings.
    pub const ALL: [Form; 12] = [
        Form::Spike(0),
        Form::Spike(1),
        Form::Spike(2),
        Form::Spike(SHAFT),
        Form::Massive,
        Form::Flowstone,
        Form::Rimstone,
        Form::Pearls,
        Form::Straws,
        Form::Curtain(false),
        Form::Curtain(true),
        Form::Capital,
    ];

    /// The variant a form is written as under `kind`'s id, or `None` for a
    /// form the kind does not grow: a gour does not hang and a straw does
    /// not stand, and an icicle is only ever a spike.
    pub fn variant(self, kind: BlockId) -> Option<u8> {
        let kind = block_kind(kind);
        let hangs = kind == BLOCK_STALACTITE;
        match (self, hangs) {
            (Form::Spike(size), _) if kind != BLOCK_ICICLE || size < SHAFT => Some(size.min(SIZES - 1)),
            _ if kind == BLOCK_ICICLE => None,
            (Form::Massive, false) => Some(SIZES),
            (Form::Flowstone, false) => Some(SIZES + 1),
            (Form::Rimstone, false) => Some(SIZES + 2),
            (Form::Pearls, false) => Some(SIZES + 3),
            (Form::Straws, true) => Some(SIZES),
            (Form::Curtain(false), true) => Some(SIZES + 1),
            (Form::Curtain(true), true) => Some(SIZES + 2),
            (Form::Capital, true) => Some(SIZES + 3),
            _ => None,
        }
    }
}

/// `kind` grown as `form`. A form the kind does not grow comes back as its
/// largest tip rather than as an id nothing draws.
pub fn formed(kind: BlockId, form: Form) -> BlockId {
    let variant = form.variant(kind).unwrap_or(SIZES - 2);
    block_kind(kind) | (BlockId::from(variant) << VARIANT_SHIFT)
}

/// Which form a piece of dripstone -- or an icicle, which is only ever a
/// spike -- is.
pub fn form(id: BlockId) -> Form {
    let variant = ((id & VARIANT_MASK) >> VARIANT_SHIFT) as u8;
    if variant < SIZES || block_kind(id) == BLOCK_ICICLE {
        return Form::Spike(variant.min(SIZES - 2 + u8::from(block_kind(id) != BLOCK_ICICLE)));
    }
    match (block_kind(id) == BLOCK_STALACTITE, variant - SIZES) {
        (false, 0) => Form::Massive,
        (false, 1) => Form::Flowstone,
        (false, 2) => Form::Rimstone,
        (false, _) => Form::Pearls,
        (true, 0) => Form::Straws,
        (true, 1) => Form::Curtain(false),
        (true, 2) => Form::Curtain(true),
        (true, _) => Form::Capital,
    }
}

/// Is this drawn, aimed at and walked into as tiers of boxes -- dripstone
/// of any form, or an icicle? The mesher, the collider and the aim ask
/// this; the rules that are calcite's alone ask [`is_dripstone`].
#[inline]
pub fn in_tiers(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_STALAGMITE | BLOCK_STALACTITE | BLOCK_ICICLE)
}

/// Is this an icicle, of any size?
#[inline]
pub fn is_icicle(id: BlockId) -> bool {
    block_kind(id) == BLOCK_ICICLE
}

/// Does a fall onto this cut -- a stalagmite's tip or shaft, and nothing
/// of the floor's other forms? A gour, a sheet of flowstone and the stump
/// of a massive column are things to land on; a point is not.
#[inline]
pub fn cuts(id: BlockId) -> bool {
    block_kind(id) == BLOCK_STALAGMITE && matches!(form(id), Form::Spike(_))
}

/// The size that is a straight post filling its cell -- the length of a
/// column below its tip. See [`SIZES`] and [`column`].
pub const SHAFT: u8 = 3;

/// A stalagmite's tiers, by size, as (width, bottom, top) in sixteenths of
/// a cell, standing on the floor. A stalactite is the same numbers hung
/// from the roof ([`tiers`] turns them over).
///
/// **Stepped, not sloped.** Every model in this world is boxes on whole
/// sixteenths, and a cone of three or four boxes reads as a cone from a
/// step away. Even widths only, so each tier is centred on whole sixteenths
/// and its picture lands on texels (`mesh::push_box`).
///
/// The largest fills its cell to the roof: a column of two -- a stalagmite
/// under a stalactite, which is where the generator puts most of them --
/// then reads as one spike reaching for the other.
const TIERS: [&[Sixteenths]; SIZES as usize] = [
    &[tier(4, 0, 3), tier(2, 3, 6)],
    &[tier(6, 0, 4), tier(4, 4, 8), tier(2, 8, 11)],
    &[tier(8, 0, 5), tier(6, 5, 10), tier(4, 10, 14), tier(2, 14, 16)],
    // The shaft: one box, as wide as the largest tip's foot and as tall as
    // its cell, so a tip of that size set on top of it continues the same
    // stone without a step. It is not a spike and is never laid on its own
    // (`column`); the tests that say a piece of dripstone narrows toward
    // its point ask it of the tips.
    &[tier(8, 0, 16)],
];

/// A tier of a spike, `width` across and centred in its cell, from
/// `bottom` to `top` measured from the root.
const fn tier(width: u8, bottom: u8, top: u8) -> Sixteenths {
    (8 - width / 2, bottom, 8 - width / 2, 8 + width / 2, top, 8 + width / 2)
}

/// A box of a form, `(x0, y0, z0, x1, y1, z1)` in sixteenths, measured from
/// the root: up from the floor for what stands, down from the roof for what
/// hangs ([`tiers`] turns those over).
type Sixteenths = (u8, u8, u8, u8, u8, u8);

/// **The forms past the spikes, each as a handful of boxes** -- the same
/// stepped, whole-sixteenth drawing the spikes are, and for their reason:
/// the collider, the aim and the mesher already read a piece of dripstone
/// as boxes ([`tiers`]), so a form that is boxes is a form those three
/// learn nothing new for.
///
/// Rejected: **Blockbench models** through the furniture path
/// (`workstations/kiln.bbmodel`). A model is drawn by the model pass and
/// aimed at by its own boxes, and a cave grows thousands of these: every
/// one would be a model instance where a piece of dripstone is twenty
/// faces in the chunk's own mesh. And the shapes are a dozen boxes each --
/// nothing a model file draws that this table cannot.
///
/// The root box comes first in every form, so the tests that ask "does it
/// touch the rock it grows from" ask the first box, as of the spikes.
const MASSIVE: &[Sixteenths] = &[
    // A rounded square twelve through: the core and a rib a sixteenth proud
    // on each side, so the column does not read as a pillar of masonry.
    // Ribs beside the core and not through it: two boxes overlapping lay
    // two faces in one plane, and the pair flickers (`model_overlap`).
    (2, 0, 2, 14, 16, 14),
    (1, 0, 5, 2, 16, 11),
    (14, 0, 5, 15, 16, 11),
    (5, 0, 1, 11, 16, 2),
    (5, 0, 14, 11, 16, 15),
];
const FLOWSTONE: &[Sixteenths] = &[
    // A sheet over most of the floor and lobes poured over it off-centre:
    // centred, the lobes read as a cake. Edge to edge, never overlapping,
    // for the column's reason.
    (0, 0, 1, 16, 2, 15),
    (1, 0, 0, 15, 1, 1),
    (1, 0, 15, 15, 1, 16),
    (3, 2, 2, 12, 4, 11),
    (5, 4, 4, 10, 5, 9),
    (9, 2, 11, 14, 3, 15),
];
const RIMSTONE: &[Sixteenths] = &[
    // The dished floor, and the rim three sixteenths high round it.
    (0, 0, 0, 16, 1, 16),
    (0, 1, 0, 16, 3, 2),
    (0, 1, 14, 16, 3, 16),
    (0, 1, 2, 2, 3, 14),
    (14, 1, 2, 16, 3, 14),
];
const PEARLS: &[Sixteenths] = &[
    (0, 0, 0, 16, 1, 16),
    (0, 1, 0, 16, 3, 2),
    (0, 1, 14, 16, 3, 16),
    (0, 1, 2, 2, 3, 14),
    (14, 1, 2, 16, 3, 14),
    // Three pearls in the dish, two sizes, never touching.
    (4, 1, 4, 6, 3, 6),
    (9, 1, 7, 11, 3, 9),
    (6, 1, 10, 7, 2, 11),
];
const STRAWS: &[Sixteenths] = &[
    // A crust on the roof they hang from, and seven tubes a sixteenth
    // thick of seven lengths: straws are as thin as a drop is wide, and a
    // cluster of one length is a comb.
    (2, 0, 2, 14, 1, 14),
    (3, 1, 4, 4, 9, 5),
    (7, 1, 2, 8, 5, 3),
    (11, 1, 5, 12, 12, 6),
    (5, 1, 9, 6, 7, 10),
    (9, 1, 11, 10, 10, 12),
    (12, 1, 12, 13, 4, 13),
    (2, 1, 12, 3, 6, 13),
];
const CURTAIN_X: &[Sixteenths] = &[
    // A sheet two sixteenths thin, waving across its line a sixteenth at a
    // time, its lower edge ragged. Both ends at z 7..9, so the next cell
    // of the same crack carries the sheet on without a step.
    (0, 0, 7, 4, 10, 9),
    (4, 0, 8, 8, 13, 10),
    (8, 0, 6, 12, 8, 8),
    (12, 0, 7, 16, 11, 9),
];
const CURTAIN_Z: &[Sixteenths] = &[
    (7, 0, 0, 9, 10, 4),
    (8, 0, 4, 10, 13, 8),
    (6, 0, 8, 8, 8, 12),
    (7, 0, 12, 9, 11, 16),
];
const CAPITAL: &[Sixteenths] = &[
    // Flared where it meets the roof, then the massive column's own
    // section, so a column of them reads as one stone floor to roof.
    (1, 0, 1, 15, 4, 15),
    (2, 4, 2, 14, 16, 14),
    (1, 4, 5, 2, 16, 11),
    (14, 4, 5, 15, 16, 11),
    (5, 4, 1, 11, 16, 2),
    (5, 4, 14, 11, 16, 15),
];

/// The box a body meets in each form past the spikes, in [`Sixteenths`].
///
/// **One box, as for the spikes** (see [`BODY_WIDTH`]). The floor's forms
/// are low enough to be walked up -- a gour's rim and a sheet of flowstone
/// are under the half block a step climbs -- and the hanging ones are as
/// deep as their longest part, so a head meets a curtain where it is drawn.
fn form_body(form: Form) -> Sixteenths {
    match form {
        Form::Massive | Form::Capital => (2, 0, 2, 14, 16, 14),
        Form::Flowstone => (1, 0, 1, 15, 4, 15),
        Form::Rimstone | Form::Pearls => (0, 0, 0, 16, 3, 16),
        Form::Straws => (2, 0, 2, 13, 12, 13),
        Form::Curtain(false) => (0, 0, 6, 16, 13, 10),
        Form::Curtain(true) => (6, 0, 0, 10, 13, 16),
        Form::Spike(_) => unreachable!("a spike's body is its width and length"),
    }
}

/// How wide the box a body meets is, by size, in sixteenths.
///
/// **One box, and narrower than the foot of the spike.** A collider that
/// walked the tiers would be three boxes where every other gatherer of
/// boxes expects one (`geometry::block_box`), and the first one to forget
/// the other two is a player standing inside the base. The foot's own
/// width was the other choice, and it put a solid ledge in the air beside
/// the tip that a player could stand on without touching anything drawn.
/// The middle is what an eye takes a spike's thickness to be.
const BODY_WIDTH: [u8; SIZES as usize] = [4, 4, 6, 6];

/// The shortest fall onto a point that cuts.
///
/// **Two blocks, over a jump.** A standing jump peaks at about a block and
/// a half (`physics::JUMP_VELOCITY` against its gravity), and a player who
/// hops off the top of a small stalagmite has not fallen on anything. Two
/// is the first ledge somebody chose to drop from -- and it is under the
/// three blocks a fall starts to hurt at, which is the point: a drop that
/// is free onto rock is not free onto a spike.
pub const SPIKE_FROM_BLOCKS: f32 = 2.0;

/// Health a spike costs, on top of the fall's own.
pub const SPIKE_DAMAGE: f32 = 2.0;

/// How bad the cut is from the shortest fall that cuts, on the scale
/// `injury::Injuries::inflict` takes: past `injury::CUT_CLOTS_BELOW`, so it
/// bleeds until it is dressed. A spike that cut and clotted on its own
/// would be a scratch nobody changed their plans for.
pub const SPIKE_CUT: f32 = 0.4;

/// ...and how much worse for every block fallen past that.
pub const SPIKE_CUT_PER_BLOCK: f32 = 0.1;

/// Is this a stalagmite or a stalactite, of any size or form?
#[inline]
pub fn is_dripstone(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_STALAGMITE | BLOCK_STALACTITE)
}

/// Does this one hang from the roof rather than stand on the floor? An
/// icicle hangs too.
#[inline]
pub fn hangs(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_STALACTITE | BLOCK_ICICLE)
}

/// Which of the [`SIZES`], 0 the smallest tip and [`SHAFT`] the straight
/// post -- which is not a fourth tip and is not bigger than the third. A
/// form past the spikes ([`Form`]) reads as the shaft: it has no size, and
/// the shaft is the one size that claims no point.
#[inline]
pub fn size(id: BlockId) -> u8 {
    match form(id) {
        Form::Spike(size) => size,
        _ => SHAFT,
    }
}

/// `kind` at `size`. An icicle is three tips and no shaft: it hangs a cell
/// at a time and never builds a column.
#[inline]
pub fn sized(kind: BlockId, size: u8) -> BlockId {
    let largest = if block_kind(kind) == BLOCK_ICICLE { SIZES - 2 } else { SIZES - 1 };
    block_kind(kind) | (BlockId::from(size.min(largest)) << VARIANT_SHIFT)
}

/// The tallest and shortest column the water builds, in cells. See
/// [`column`].
///
/// **Four, because that is as far as one reads as one spike.** A column of
/// five is a pillar, and a pillar of dripstone in a chamber four high is a
/// wall a player cannot see past; two is the shortest thing that is a
/// column rather than a cone. Between them the height is the only thing a
/// player reads off a chamber -- taller where the water came faster -- so
/// the roll spends itself on height and not on a size a body away is not
/// distinguishable.
pub const TALLEST: u8 = 4;
/// ...and the shortest. See [`TALLEST`].
pub const SHORTEST: u8 = 2;
const _: () = assert!(SHORTEST >= 2 && TALLEST > SHORTEST);

/// The sizes of a column `height` cells long, **root first**: the shaft
/// repeated, and `tip` at the far end.
///
/// A column is one spike, so only its last cell narrows. The alternative --
/// stepping the size down cell by cell, 2, 1, 0 -- was drawn and thrown
/// away: each size's *foot* is wider than the tip of the size below it
/// (`TIERS`), so the steps read as a stack of mushrooms rather than as a
/// spike, and the wider the column the worse it looked.
pub fn column(height: u8, tip: u8) -> impl Iterator<Item = u8> {
    let height = height.max(1);
    // **A column's tip is the largest of the three whatever was asked
    // for.** The shaft is one width, and the foot of a smaller tip is
    // narrower than it (`TIERS`), so a thin cone on a thick post reads as a
    // step in rather than as a taper -- the same fault the rejected
    // size-by-size stepping had, one cell further up. What the caller asks
    // for is what a *lone* cell gets, which is where a rolled size still
    // says something.
    let tip = if height > 1 { SIZES - 2 } else { tip.min(SIZES - 2) };
    (0..height).map(move |i| if i + 1 == height { tip } else { SHAFT })
}

/// Which rock the water actually builds dripstone out of.
///
/// **The carbonates and nothing else.** Dripstone is the rock dissolved
/// upstream and laid down again, and only a rock that dissolves in rainwater
/// does that: limestone, the chalk and dolomite that are its kin, and the
/// marble that is limestone cooked (`ground`'s pairings say the same). A
/// spike of stone hanging out of a granite roof was the thing that said this
/// cave was nowhere in particular.
///
/// **Not the same question as [`grows_from`]**, and they are deliberately
/// two. This one is where a spike *forms*; that one is what will *hold* one
/// that is already there, and it stayed as wide as it was because narrowing
/// it would have taken down every stalactite in every world generated before
/// this -- the support pass asks it of the rock over a spike the moment the
/// chunk loads, and a granite roof would have rained its spikes onto the
/// floor of a cave the player had walked through yesterday.
#[inline]
pub fn forms_in(ground: BlockId) -> bool {
    matches!(block_kind(ground), BLOCK_LIMESTONE | BLOCK_CHALK | BLOCK_DOLOMITE | BLOCK_MARBLE)
}

/// Will `ground` hold `piece` -- the cell its root sits against?
///
/// The rock of [`grows_from`], **or more of the same spike**: a column is
/// several cells and every cell above the first stands on the one below it.
/// One direction only, because a stalagmite hanging from a stalactite is two
/// spikes that happen to touch and not a cell held by the one over it.
#[inline]
pub fn stands_on(piece: BlockId, ground: BlockId) -> bool {
    // The carbonates are here and not in [`grows_from`] on purpose:
    // `grows_from` is the list the older generators *grew* by, and a rock
    // added to it is a rock those worlds start hanging spikes off in every
    // chunk nobody has walked into yet (`Scale`). What will *hold* one is a
    // wider question and safe to widen.
    grows_from(ground) || forms_in(ground) || block_kind(ground) == block_kind(piece)
}

/// Can a piece of dripstone grow from this?
///
/// **The rocks under the soil and nothing else.** Dripstone is rock the
/// water put back, and it grows out of the rock the water came through --
/// never out of soil, a player's wall or a tree. Basalt too: a dyke crosses
/// a cave now and then, and a stalactite that fell off the roof the moment
/// the rock over it changed colour would be the grass-on-stone mistake.
#[inline]
pub fn grows_from(ground: BlockId) -> bool {
    matches!(
        block_kind(ground),
        BLOCK_STONE | BLOCK_LIMESTONE | BLOCK_SANDSTONE | BLOCK_GRANITE | BLOCK_BASALT
    )
}

/// The boxes a piece of dripstone is drawn as, (from, to) in sixteenths of
/// its cell, foot first.
pub fn tiers(id: BlockId) -> impl Iterator<Item = ([f32; 3], [f32; 3])> {
    let hangs = hangs(id);
    boxes(id).iter().map(move |&b| placed(b, hangs, 16.0))
}

/// A box measured from its root, turned into the cell: hung from the roof
/// when `hangs`, and scaled to `cell` units a cell (16 for sixteenths, 1
/// for cells).
fn placed((x0, y0, z0, x1, y1, z1): Sixteenths, hangs: bool, cell: f32) -> ([f32; 3], [f32; 3]) {
    let s = |v: u8| f32::from(v) * cell / 16.0;
    let (lo, hi) = if hangs { (cell - s(y1), cell - s(y0)) } else { (s(y0), s(y1)) };
    ([s(x0), lo, s(z0)], [s(x1), hi, s(z1)])
}

/// The boxes of a piece, measured from its root. See [`TIERS`] and the
/// forms' tables.
fn boxes(id: BlockId) -> &'static [Sixteenths] {
    match form(id) {
        Form::Spike(size) => TIERS[usize::from(size)],
        Form::Massive => MASSIVE,
        Form::Flowstone => FLOWSTONE,
        Form::Rimstone => RIMSTONE,
        Form::Pearls => PEARLS,
        Form::Straws => STRAWS,
        Form::Curtain(false) => CURTAIN_X,
        Form::Curtain(true) => CURTAIN_Z,
        Form::Capital => CAPITAL,
    }
}

/// How far from its root to its tip, in cells.
pub fn length(id: BlockId) -> f32 {
    boxes(id).iter().map(|&(_, _, _, _, top, _)| f32::from(top)).fold(0.0, f32::max) / 16.0
}

/// The box a body meets, (min, max) in cells from the corner of its cell.
/// See [`BODY_WIDTH`] for why it is one box and how wide, and `form_body`
/// for the forms past the spikes.
pub fn body(id: BlockId) -> ([f32; 3], [f32; 3]) {
    match form(id) {
        Form::Spike(size) => {
            let half = BODY_WIDTH[usize::from(size)] / 2;
            let reach = (length(id) * 16.0) as u8;
            placed((8 - half, 0, 8 - half, 8 + half, reach, 8 + half), hangs(id), 1.0)
        }
        other => placed(form_body(other), hangs(id), 1.0),
    }
}

/// Is a player standing at `feet` standing on the point of a stalagmite?
///
/// **On its tip, not beside it.** The cells under the player's footprint
/// are asked, and one counts when it is a stalagmite whose top is where the
/// feet are and whose box is under them: a player who landed on the floor
/// next to a spike landed on the floor. A stalactite never counts -- nobody
/// lands on the underside of one.
pub fn spike_under(feet: (f64, f64, f64), block_at: impl Fn(i32, i32, i32) -> BlockId) -> bool {
    /// How far off the tip the feet may be and still be on it: the
    /// collider rests on the box within a contact skin, and a server
    /// reading a transform a tick late sees a hair of settling.
    const ON_TOP: f64 = 0.1;
    const PLAYER_HALF_WIDTH: f64 = crate::geometry::PLAYER_HALF_WIDTH as f64;
    let (x, y, z) = feet;
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        return false;
    }
    let cy = (y - ON_TOP).floor() as i32;
    let (x0, x1) = ((x - PLAYER_HALF_WIDTH).floor() as i32, (x + PLAYER_HALF_WIDTH).floor() as i32);
    let (z0, z1) = ((z - PLAYER_HALF_WIDTH).floor() as i32, (z + PLAYER_HALF_WIDTH).floor() as i32);
    for cz in z0..=z1 {
        for cx in x0..=x1 {
            let block = block_at(cx, cy, cz);
            // The points only: a gour's rim or the top of a massive
            // column's stump is the floor (`cuts`).
            if !cuts(block) {
                continue;
            }
            let (min, max) = body(block);
            let top = f64::from(cy) + f64::from(max[1]);
            let under = x + PLAYER_HALF_WIDTH > f64::from(cx) + f64::from(min[0])
                && x - PLAYER_HALF_WIDTH < f64::from(cx) + f64::from(max[0])
                && z + PLAYER_HALF_WIDTH > f64::from(cz) + f64::from(min[2])
                && z - PLAYER_HALF_WIDTH < f64::from(cz) + f64::from(max[2]);
            if under && (y - top).abs() <= ON_TOP {
                return true;
            }
        }
    }
    false
}

/// How bad a cut a fall of `distance` blocks onto a spike leaves, or `None`
/// for a drop too short to cut. See [`SPIKE_FROM_BLOCKS`].
pub fn spike_cut(distance: f32) -> Option<f32> {
    if !distance.is_finite() || distance < SPIKE_FROM_BLOCKS {
        return None;
    }
    Some((SPIKE_CUT + (distance - SPIKE_FROM_BLOCKS) * SPIKE_CUT_PER_BLOCK).min(1.0))
}

#[cfg(test)]
#[path = "dripstone_tests.rs"]
mod tests;
