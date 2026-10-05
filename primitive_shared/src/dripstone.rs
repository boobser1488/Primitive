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
//! Three other uses were weighed and put down:
//!
//! * *A source of lime -- snapped off, burnt, a mortar or a flux.* The
//!   game has no lime, no mortar and no flux, and giving dripstone a use
//!   means writing all three. That is a branch of content, and the reef
//!   already turned the same shortcut down for the same reason
//!   (`types::BLOCK_BRAIN_CORAL`).
//! * *Drinking water: a jug under a stalactite fills.* The honest version
//!   needs a dripping tick, a vessel that fills in place and a reason a
//!   player underground has no water -- three systems for a cave that is
//!   already a short walk from a river.
//! * *A stalactite that falls on whoever breaks the floor under it.* Unfair
//!   in the way that teaches nothing: the roof is dark, the trigger is
//!   something the player cannot see, and the lesson is "caves kill you at
//!   random".
//!
//! Broken, one gives a pebble. Rubble is what a snapped-off spike is, and
//! anything more would be a quarry a player reaches without a pick.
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
    block_kind, BlockId, BLOCK_BASALT, BLOCK_CHALK, BLOCK_DOLOMITE, BLOCK_GRANITE, BLOCK_LIMESTONE, BLOCK_MARBLE,
    BLOCK_SANDSTONE, BLOCK_STALACTITE, BLOCK_STALAGMITE, BLOCK_STONE, VARIANT_MASK, VARIANT_SHIFT,
};

/// How many sizes a piece of dripstone comes in, the shaft included.
///
/// **Three tips and a shaft.** A spike taller than its cell is a stack of
/// cells, and every cell of it below the last has to be the *same* post or
/// the column reads as a row of little cones balanced on each other's
/// points. So the fourth size is not bigger than the third: it is the
/// straight length in the middle of a column, and [`SHAFT`] is what the
/// generator stacks under a tip.
pub const SIZES: u8 = 4;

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
const TIERS: [&[(u8, u8, u8)]; SIZES as usize] = [
    &[(4, 0, 3), (2, 3, 6)],
    &[(6, 0, 4), (4, 4, 8), (2, 8, 11)],
    &[(8, 0, 5), (6, 5, 10), (4, 10, 14), (2, 14, 16)],
    // The shaft: one box, as wide as the largest tip's foot and as tall as
    // its cell, so a tip of that size set on top of it continues the same
    // stone without a step. It is not a spike and is never laid on its own
    // (`column`); the tests that say a piece of dripstone narrows toward
    // its point ask it of the tips.
    &[(8, 0, 16)],
];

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

/// Is this a stalagmite or a stalactite, of any size?
#[inline]
pub fn is_dripstone(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_STALAGMITE | BLOCK_STALACTITE)
}

/// Does this one hang from the roof rather than stand on the floor?
#[inline]
pub fn hangs(id: BlockId) -> bool {
    block_kind(id) == BLOCK_STALACTITE
}

/// Which of the [`SIZES`], 0 the smallest tip and [`SHAFT`] the straight
/// post -- which is not a fourth tip and is not bigger than the third.
#[inline]
pub fn size(id: BlockId) -> u8 {
    (((id & VARIANT_MASK) >> VARIANT_SHIFT) as u8).min(SIZES - 1)
}

/// `kind` at `size`.
#[inline]
pub fn sized(kind: BlockId, size: u8) -> BlockId {
    block_kind(kind) | (BlockId::from(size.min(SIZES - 1)) << VARIANT_SHIFT)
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
    TIERS[size(id) as usize].iter().map(move |&(width, bottom, top)| {
        let (lo, hi) = (8.0 - f32::from(width) / 2.0, 8.0 + f32::from(width) / 2.0);
        let (y0, y1) = if hangs {
            (16.0 - f32::from(top), 16.0 - f32::from(bottom))
        } else {
            (f32::from(bottom), f32::from(top))
        };
        ([lo, y0, lo], [hi, y1, hi])
    })
}

/// How far from its root to its tip, in cells.
pub fn length(id: BlockId) -> f32 {
    TIERS[size(id) as usize].iter().map(|&(_, _, top)| f32::from(top)).fold(0.0, f32::max) / 16.0
}

/// The box a body meets, (min, max) in cells from the corner of its cell.
/// See [`BODY_WIDTH`] for why it is one box and how wide.
pub fn body(id: BlockId) -> ([f32; 3], [f32; 3]) {
    let half = f32::from(BODY_WIDTH[size(id) as usize]) / 32.0;
    let (lo, hi) = (0.5 - half, 0.5 + half);
    let (y0, y1) = if hangs(id) { (1.0 - length(id), 1.0) } else { (0.0, length(id)) };
    ([lo, y0, lo], [hi, y1, hi])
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
            if block_kind(block) != BLOCK_STALAGMITE {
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
