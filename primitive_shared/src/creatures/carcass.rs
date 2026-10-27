//! **How a carcass lies**, and so where it is drawn, walked into, stood on,
//! aimed at and outlined: one answer, written into the block. The dead
//! player's body was given this first (`corpse`); this is the same answer
//! for an animal.
//!
//! "Некоторые туши висят над землёй, и коллизия у них странная." Both halves
//! were true, and they were two faults:
//!
//! * **The hanging** was the client measuring a carcass by parts it does not
//!   draw. A carcass is the animal's own model rolled on its side
//!   (`animal_model::build_fallen`), placed by the lowest point of that rolled
//!   model -- and the lowest point was taken over *every* part, the grouse's
//!   spread wings and the sheep's fleece among them, while the drawing left
//!   the spread wings out (a dead bird lies with its wings folded) and the
//!   fleece too once it was cut. So a grouse lay on its spread wings that were
//!   not there, a hand above the grass, and a shorn ewe on her missing wool.
//!   That is the client's (`animal_model::fallen_pose`), and it is fixed
//!   there.
//! * **The box** was the cell's: a slab three eighths high and one block
//!   across, under a model turned to any of a thousand yaws hashed from the
//!   cell, a deer a block and a half long lying out of its cell at both ends.
//!   A player walked through the deer's head and stopped against the air
//!   beside its belly; a hare was a slab four times its size. This module is
//!   that half.
//!
//! **The carcass lies along its cell, and the box is the figure.** Which of
//! the four ways its head points is chosen by the server when the carcass is
//! laid ([`choose`]): the one nearest the way the animal faced as it fell, so
//! the body the client rolls over (`entities`'s going down) is already lying
//! where the block will draw it -- unless that way puts it into a wall, which
//! costs more than a turn. It is written into the block's spare bits
//! ([`LIE_MASK`]) and everything after reads it back: the box a player walks
//! into and stands on ([`lie_collider`], through `geometry::block_box`), the
//! outline and the aim ([`lie_box`]), and the yaw the client draws the model
//! at ([`lie_yaw`]). The figure is centred on its cell and is never more than
//! `geometry::BOX_OVERHANG` out of it -- the palm's and the body's
//! arrangement, which every collider already looks that far for.
//!
//! Three answers were weighed, the body's three:
//!
//! * *The cell's box, the model squeezed or turned to fit.* A deer is not a
//!   block long; a deer folded to a block is not the deer that fell.
//! * *A box of its own outside the block world*, an entity's AABB: a second
//!   kind of solid every collider on both sides of the wire would have to
//!   learn, for one thing that never moves.
//! * **The block's box, out of its cell along the figure (chosen).** Every
//!   collider already asks the ring of cells round a body for boxes that
//!   leave theirs, and the carcass stays a block to break, butcher, rot and
//!   save.
//!
//! **Axis-aligned, and the figure is turned to the axis**, for the body's
//! reason: a box is axis-aligned everywhere it is asked, and a deer lying
//! diagonally is either a box a block and a half square or a deer poking out
//! of both ends of one. Turned at most an eighth of a circle from the way it
//! faced, eased in while it falls.
//!
//! **The figure is a table here, measured off the drawn models**, because the
//! models are the client's files and the rules are this crate's: the shared
//! crate cannot read a `.bbmodel`. The client measures its own drawing
//! against this table (`every_carcass_lies_inside_the_box_it_is_walked_into`),
//! so a redrawn model that outgrows its row is a red test and not a deer half
//! out of its box.

use crate::animals::Species;
use crate::corpse::Ground;
use crate::types::{BlockId, WOOD_HIGH_BIT, WOOD_LOW_SHIFT};

/// Where a carcass keeps how it lies: the three bits a piece of furniture
/// spends on its wood, which a carcass and a skeleton have no use for -- the
/// variant field under them is the carcass's cuts and the skeleton's species.
/// Ten and eleven are the quarter the head points to; fifteen says it was
/// laid by this rule at all ([`LAID`]).
pub const LIE_MASK: BlockId = (0b11 << WOOD_LOW_SHIFT) | WOOD_HIGH_BIT;

/// **The carcass was laid along its cell**, as opposed to a carcass or a
/// skeleton from before this rule. A carcass from before reads as quarter
/// nought -- along +x -- and is drawn and boxed so, which is a carcass
/// somebody can still find and cut. A *skeleton* from before keeps the yaw it
/// was always drawn at (`animal_model::carcass_yaw`'s hash), because a
/// skeleton lies in the world for good and turning every old one over on an
/// update is a change nobody asked for; this bit is how the mesher tells the
/// two apart.
pub const LAID: BlockId = WOOD_HIGH_BIT;

/// How high a carcass is stood on: the bag's half a cell, as a body's is
/// (`corpse::STOOD_ON`). See [`lie_collider`].
pub const STOOD_ON: f32 = crate::corpse::STOOD_ON;

/// The box round a carcass lying head along +x, about the middle of its
/// footprint on the floor: half its length, its height, half its width -- the
/// width being the legs, which lie out to one side. In blocks, measured off
/// the drawn model (`animal_model::build_fallen`) and rounded out to a
/// sixty-fourth; `None` for a species that leaves no carcass.
///
/// `stage` is how many cuts have been made: a sheep's fleece is its first
/// cut, and what lies there after it is a smaller animal.
///
/// **The python is the one figure longer than a collider looks**: three blocks
/// and a third nose to tail, against the three a box may span centred on its
/// cell (`geometry::BOX_OVERHANG` either side). Its box stops there and the
/// last sixth of a block of head and tail lies out of it -- a snake's tip, not
/// a deer's head, and the price of not widening every collider's ring by a
/// cell for one animal.
pub fn figure(species: Species, stage: usize) -> Option<[f32; 3]> {
    let longest = 0.5 + crate::geometry::BOX_OVERHANG;
    // [half the length, the height, half the width]
    let [along, high, across]: [f32; 3] = match species {
        Species::Hare => [0.4375, 0.515625, 0.375],
        Species::Deer => [0.9375, 0.640625, 0.875],
        Species::Boar => [0.90625, 0.765625, 0.53125],
        Species::Wolf => [1.0, 0.515625, 0.53125],
        // The fleece is the first cut, and the ewe under it is smaller.
        Species::Sheep if stage > 0 => [0.90625, 0.640625, 0.5],
        Species::Sheep => [0.90625, 0.890625, 0.5],
        Species::Bear => [1.0625, 0.890625, 0.6875],
        Species::Fowl => [0.4375, 0.328125, 0.28125],
        Species::Zebra => [1.03125, 0.515625, 0.8125],
        Species::Antelope => [0.6875, 0.515625, 0.5625],
        Species::Lion => [0.96875, 0.640625, 0.53125],
        Species::Horse => [1.40625, 0.640625, 0.9375],
        Species::Elk => [1.375, 1.015625, 1.125],
        Species::Fox => [0.84375, 0.390625, 0.40625],
        Species::Beaver => [0.71875, 0.390625, 0.25],
        Species::Turtle => [0.46875, 0.453125, 0.21875],
        Species::Python => [1.65625, 0.453125, 0.09375],
        Species::Ostrich => [0.84375, 0.765625, 1.125],
        _ => return None,
    };
    species.carcass()?;
    Some([along.min(longest), high, across.min(longest)])
}

/// Which way a carcass `id` lies, in quarter turns from +x toward +z (the
/// yaw convention of `Camera::forward`): 0 +x, 1 +z, 2 -x, 3 -z.
pub fn quarter_of(id: BlockId) -> u8 {
    ((id >> WOOD_LOW_SHIFT) & 0b11) as u8
}

/// Was `id` laid along its cell ([`LAID`])?
pub fn is_laid(id: BlockId) -> bool {
    id & LAID != 0
}

/// `id` laid along `quarter`.
pub fn with_quarter(id: BlockId, quarter: u8) -> BlockId {
    (id & !LIE_MASK) | (BlockId::from(quarter & 0b11) << WOOD_LOW_SHIFT) | LAID
}

/// `to` lying the way `from` lies: what a cut and a rot keep.
pub fn lying_as(to: BlockId, from: BlockId) -> BlockId {
    (to & !LIE_MASK) | (from & LIE_MASK)
}

/// **A small animal comes off the ground whole**: a hare, a bird and a fox
/// are carried home by the legs, as they always have been, and taken apart
/// in the pack with a knife ("собирать маленьких животных в виде тушек и
/// разделывать их прямо в инвентаре"). The fist on one of these used to
/// destroy it -- the rule that stopped a hunter punching dinner out of a
/// deer -- and for a hare it was only a loss: there was nothing to decide
/// but whether to kneel in the grass.
///
/// **Only these three.** A deer is sixty kilos and a boar more, and how a
/// big animal gets home is a mechanic of its own still to be found, not a
/// sack. The beaver, at twenty, is left with the big ones.
///
/// Rejected: **butchering in the pack as a recipe** -- the carcass in, all
/// its cuts out. A recipe makes one thing, and the cut-by-cut order is
/// where the tool decides (`animals::butcher`: an axe tears the skin, a
/// blunt knife gives a piece less); in the pack a knife dropped on the body
/// makes the next cut, exactly as a click on it in the grass does.
pub fn carried_whole(id: BlockId) -> bool {
    matches!(Species::of_carcass(id), Some(Species::Hare | Species::Fowl | Species::Fox))
}

/// The carcass as it is carried: cut as far as it was cut, and lying no way
/// at all -- the lie is where it lay in its cell, and a pack has no cells.
/// Fresh: see [`with_carried_age`] for one picked up after it had lain.
pub fn as_carried(id: BlockId) -> BlockId {
    id & !LIE_MASK
}

/// How many steps of the rot clock a carcass keeps before it is spoiled.
///
/// Five, at four steps a day, is a day and a quarter. Deliberately
/// *longer* than raw meat in a pack (which is a day, `food`): a whole
/// animal in its own skin keeps better than a cut in a bag, and the
/// number has to leave room for a hunt that goes wrong -- you should be
/// able to kill a deer at dusk, sleep through the night you could not
/// survive outside, and still have breakfast. **Here and not in the
/// server's carrion** since a hare carried whole keeps on the same clock in
/// the pack as it did in the grass, and the pack's ageing is shared.
pub const STEPS_TO_SPOIL: u8 = 5;

/// **How old a carcass carried whole is**, in steps of the rot clock.
///
/// **In the three bits that say how it lies**, because they are the only
/// ones it has spare: its variant is the stage of butchering, which is the
/// reason the carcasses on the ground keep their age in the server's map
/// (`logic::carrion`) and not in the block. A carcass in a pack lies no way
/// at all ([`as_carried`]), so there the lie's bits are free -- and three of
/// them are eight values, more than the [`STEPS_TO_SPOIL`] a carcass has.
///
/// It used to have no age in the pack, and a hare in a chest kept for ever:
/// the one meat in the game a player could stockpile, by not cutting it.
pub fn carried_age(id: BlockId) -> u8 {
    quarter_of(id) | if is_laid(id) { 0b100 } else { 0 }
}

/// **A cut off a carcass `age` steps old is as old as the body it came off**:
/// meat out of a hare two steps dead is two steps of meat old, on the meat's
/// own rate (`food::rot_per_step`). Meat used to come off any carcass fresh,
/// in the grass and in the pack alike, and a body a day dead was the way to
/// make fresh meat out of stale; the skin, the sinew and the bone do not go
/// off, and come off as they are.
pub fn cut_at_age(what: BlockId, age: u8) -> BlockId {
    if !crate::food::is_perishable(what) || age == 0 {
        return what;
    }
    let stage = u16::from(crate::food::rot_per_step(what)) * u16::from(age);
    crate::food::with_rot_stage(what, stage.min(u16::from(crate::food::LAST_ROT_STAGE)) as u8)
}

/// `id` carried at `age` steps old. The cut, the species and the rest of the
/// block are kept.
pub fn with_carried_age(id: BlockId, age: u8) -> BlockId {
    let age = age.min(0b111);
    (id & !LIE_MASK) | (BlockId::from(age & 0b11) << WOOD_LOW_SHIFT) | if age & 0b100 != 0 { LAID } else { 0 }
}

/// The yaw a carcass lying `quarter` is drawn at, in radians.
pub fn lie_yaw(quarter: u8) -> f32 {
    f32::from(quarter & 0b11) * std::f32::consts::FRAC_PI_2
}

/// The quarter nearest `yaw`: where a body falling at `yaw` lies, all else
/// equal, and where the client turns it toward while it goes down.
pub fn nearest_quarter(yaw: f32) -> u8 {
    ((yaw / std::f32::consts::FRAC_PI_2).round().rem_euclid(4.0) as u8) & 0b11
}

/// The box `figure` fills lying `quarter`, from its cell's corner on its
/// floor, centred on the cell.
fn placed(figure: [f32; 3], quarter: u8) -> ([f32; 3], [f32; 3]) {
    let [along, high, across] = figure;
    let (x, z) = if quarter & 1 == 0 { (along, across) } else { (across, along) };
    ([0.5 - x, 0.0, 0.5 - z], [0.5 + x, high, 0.5 + z])
}

/// The species and the cuts of a carcass block, if it is one.
fn carcass(id: BlockId) -> Option<(Species, usize)> {
    Species::of_carcass(id).map(|species| (species, crate::animals::butchering_stage(id)))
}

/// **The box a carcass `id` fills**, from its cell's corner on its floor: the
/// figure's, along whichever way it lies. What it is outlined and aimed by.
/// `None` for anything that is not a carcass.
pub fn lie_box(id: BlockId) -> Option<([f32; 3], [f32; 3])> {
    let (species, stage) = carcass(id)?;
    Some(placed(figure(species, stage)?, quarter_of(id)))
}

/// **The box a carcass is walked into and stood on**: the figure's footprint,
/// every bit as long and as wide as [`lie_box`], and no higher than
/// [`STOOD_ON`].
///
/// **Not the whole height of a big one, for the body's reason**
/// (`corpse::lie_collider`): a bear on its side is most of a block high, over
/// a step, and a bear lying across a one-wide gully would be a wall nobody
/// could cross without butchering it. Half a cell is stepped onto. A hare or
/// a grouse is lower than that anyway, and is its own height.
pub fn lie_collider(id: BlockId) -> Option<([f32; 3], [f32; 3])> {
    let (min, mut max) = lie_box(id)?;
    max[1] = max[1].min(STOOD_ON);
    Some((min, max))
}

/// Every column the footprint of `figure` lying `quarter` is over, as its
/// offset from the carcass's cell and how much of the footprint is over it.
/// A sliver at the edge of a column does not count.
fn columns(figure: [f32; 3], quarter: u8) -> impl Iterator<Item = (i32, i32, f32)> {
    let (min, max) = placed(figure, quarter);
    let over = move |lo: f32, hi: f32, at: i32| (hi.min(at as f32 + 1.0) - lo.max(at as f32)).max(0.0);
    (-2..=2)
        .flat_map(|dx| (-2..=2).map(move |dz| (dx, dz)))
        .map(move |(dx, dz)| (dx, dz, over(min[0], max[0], dx) * over(min[2], max[2], dz)))
        .filter(|&(_, _, area)| area > 0.02)
}

/// **Which way a carcass lies down**, given the way the animal faced as it
/// fell and the ground round its cell (`corpse::ground_round`).
///
/// **The least of it in a wall, then the least of it hanging over a drop,
/// then the nearest to the way it faced** -- the body's rule (`corpse::choose`)
/// and for the body's reason: a head in the stone is the one a player calls
/// broken, and a leg out over a step is merely a carcass on a slope. The
/// carcass lies on its own cell's floor (`lay_carcass` only lays one on a
/// whole floor), so a column's floor above that is a wall and below it a drop.
pub fn choose(species: Species, stage: usize, yaw: f32, ground: impl Fn(i32, i32) -> Ground) -> u8 {
    let Some(figure) = figure(species, stage) else {
        return nearest_quarter(yaw);
    };
    let mut best = (f32::MAX, nearest_quarter(yaw));
    for quarter in 0..4u8 {
        let mut cost = 0.0;
        for (dx, dz, area) in columns(figure, quarter) {
            cost += area
                * match ground(dx, dz) {
                    Ground::Wall(top) => 2.0 * top.clamp(0.0, 1.0),
                    Ground::Floor(at) => (-at).clamp(0.0, 1.0),
                };
        }
        let turn = (yaw - lie_yaw(quarter)).rem_euclid(std::f32::consts::TAU);
        let turn = turn.min(std::f32::consts::TAU - turn);
        cost += turn * 1e-3;
        if cost < best.0 {
            best = (cost, quarter);
        }
    }
    best.1
}

/// [`choose`] over the world round the carcass's cell, and the carcass to
/// write: `near(dx, dy, dz)` is the block at that offset from the cell.
pub fn laid_down(id: BlockId, yaw: f32, near: impl Fn(i32, i32, i32) -> BlockId) -> BlockId {
    let Some((species, stage)) = carcass(id) else {
        return id;
    };
    with_quarter(id, choose(species, stage, yaw, crate::corpse::ground_round(near)))
}

/// **The carcass a player's footprint is over**, if any: the top of the
/// collider of a carcass lying out of its own cell under any of the footprint
/// `((x0, z0), (x1, z1))`, read off the cells round it at height `y`. `look`
/// answers the block at a cell. Asked by the server's footing, which looks at
/// the cells under the corners of the feet and would call a player standing
/// on a deer's head, out over the next cell, a player standing on air -- see
/// `corpse::body_under`.
///
/// **The footprint and not its corners**, which is where this parts from the
/// body's: a body is nearly a block wide, and a carcass can be half that --
/// a beaver lying along a row is a strip a player stands astride with all four
/// corners over the grass on either side of it.
pub fn carcass_under(((x0, z0), (x1, z1)): ((f64, f64), (f64, f64)), y: i32, look: impl Fn(i32, i32, i32) -> Option<BlockId>) -> Option<f32> {
    let mut top: Option<f32> = None;
    for bx in x0.floor() as i32 - 2..=x1.floor() as i32 + 2 {
        for bz in z0.floor() as i32 - 2..=z1.floor() as i32 + 2 {
            let Some((min, max)) = look(bx, y, bz).and_then(lie_collider) else { continue };
            let (lo_x, lo_z) = ((x0 - f64::from(bx)) as f32, (z0 - f64::from(bz)) as f32);
            let (hi_x, hi_z) = ((x1 - f64::from(bx)) as f32, (z1 - f64::from(bz)) as f32);
            if lo_x <= max[0] && hi_x >= min[0] && lo_z <= max[2] && hi_z >= min[2] {
                let at = y as f32 + max[1];
                top = Some(top.map_or(at, |t: f32| t.max(at)));
            }
        }
    }
    top
}

#[cfg(test)]
#[path = "carcass_tests.rs"]
mod tests;
