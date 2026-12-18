//! **How a dead player's body lies**, and so where it is walked into, stood
//! on, aimed at, outlined and drawn: one answer, written into the block.
//!
//! "коллайдер игрока всё ещё вне модели ... коллайдер за спиной ... чтобы
//! коллайдер был по размеру игрока". The body was a box half a block high and
//! one across in the cell of the feet, and the figure drawn on it lay at full
//! length from the feet, hip where the feet had been, the head a block out of
//! the cell to one side at whatever angle the player last faced. The box was
//! behind the figure's back; a player walked through the chest and the head
//! and stopped against a half-block of air by the legs.
//!
//! **The body lies along its cell, and the box is the figure.** The server
//! picks, at the death, which of the four ways the head points and whether the
//! figure lies across the middle of its cell or with its feet against the
//! cell's back wall ([`Lie`], [`choose`]), and writes it into the corpse's
//! spare bits ([`LIE_MASK`]). Everything after reads it back: the box a player
//! walks into and stands on ([`lie_collider`], through `geometry::block_box`),
//! the outline and the aim ([`lie_box`]), the ground it rests on
//! ([`rest_drop`]) and the figure the client draws ([`lie_feet`],
//! [`lie_yaw`]). The figure is longer than a cell, so the box stands out of its
//! cell into the ones along it, by up to `geometry::BOX_OVERHANG` -- the palm's
//! arrangement, and the collider, the server's footing and its anti-cheat
//! already look that far for a palm.
//!
//! Three answers were weighed:
//!
//! * *Two cells, a bed's head and foot.* The honest block answer, and the most
//!   machinery: a container keyed by one cell with a partner that has to be
//!   broken, rotted, butchered, mapped and saved with it, and a second free
//!   cell the death has to find -- which a player dying in a one-wide tunnel
//!   does not have. And a pair of whole cells is still not the figure: a body
//!   is a cell and nine tenths long, not two.
//! * *A box of its own, outside the block world* -- an entity's AABB in the
//!   collider and the ray. A second kind of solid every collider on both sides
//!   of the wire would have to learn to ask, for one thing that never moves.
//! * **The block's box, out of its cell along the figure (chosen).** The block
//!   world already has things whose boxes leave their cells (a leaning palm)
//!   and every collider already asks the ring of cells round a body for them;
//!   the body is a block like any other to break, open and save.
//!
//! **Axis-aligned, and the figure is turned to the axis**, not the box to the
//! figure: a box is axis-aligned everywhere it is asked, and a body lying
//! diagonally would either be a box a block and a half square or a figure
//! poking out of its box at both ends. The turn is at most an eighth of a
//! circle from the way the player faced, eased in while they fall
//! (`remote_players::append_player`).

use crate::types::{block_kind, BlockId, BLOCK_CORPSE, WOOD_HIGH_BIT, WOOD_LOW_SHIFT};

/// The box round the fallen figure, feet at the origin and the head along +x
/// (yaw nought), in blocks: what the client draws for a dead player
/// (`player_pose`'s `Fallen`, in any garment), rounded out to a thirty-second.
/// The client measures its own figure against this
/// (`a_dead_figure_lies_inside_the_box_its_body_is_walked_into`), so a redrawn
/// figure that outgrows it is a red test and not a body half out of its box.
///
/// **Under a block wide**, which is why the dead figure's arms lie closer in
/// than they did: a body fits its cell across and lies out of it only along
/// its length. **Two thirds of a block high**, the head turned on its cheek --
/// outlined so, and stood on lower ([`lie_collider`]).
///
/// The floor is the skin's lowest point -- the cheek, the hand at the side
/// and the straight leg, which all lie on it. A snowshoe or a wool cap hangs
/// lower and goes that far into the ground: lifted clear of the lowest
/// garment, every bare body would hang over its grass.
///
/// **Two blocks long since the body lies on its chest** (it was a cell and
/// nine tenths): the head turned all the way onto its cheek and nodded to the
/// chest reaches further past the shoulders than one on the edge of its cube.
pub const FIGURE: ([f32; 3], [f32; 3]) = ([-0.84375, 0.0625, -0.46875], [1.15625, 0.625, 0.46875]);

/// How far under the floor of its box a garment of a dead figure may hang:
/// the snowshoe, the lowest (see [`FIGURE`]). Two sixteenths: its frame
/// stands that far past the sole of a straight leg lying on the ground.
pub const HEM: f32 = 0.125;

/// Where a corpse keeps how it lies: the three bits a piece of furniture
/// spends on its wood, which a body has no use for. Ten and eleven are the
/// quarter the head points to, fifteen whether the feet are against the
/// cell's back wall ([`Lie`]).
pub const LIE_MASK: BlockId = (0b11 << WOOD_LOW_SHIFT) | WOOD_HIGH_BIT;

/// How a body lies in its cell. See the module note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lie {
    /// Which way the head points, in quarter turns from +x toward +z (the
    /// yaw convention of `Camera::forward`): 0 +x, 1 +z, 2 -x, 3 -z.
    pub quarter: u8,
    /// The feet against the back wall of the cell, the head out over the cell
    /// in front; otherwise the figure lies across the middle of its cell and
    /// out of it a little at both ends. For a body that died with a wall at
    /// one end: across the middle, its head or its feet were in the wall.
    pub flush: bool,
}

impl Lie {
    /// All eight, the middle ones first.
    pub const ALL: [Lie; 8] = [
        Lie { quarter: 0, flush: false },
        Lie { quarter: 1, flush: false },
        Lie { quarter: 2, flush: false },
        Lie { quarter: 3, flush: false },
        Lie { quarter: 0, flush: true },
        Lie { quarter: 1, flush: true },
        Lie { quarter: 2, flush: true },
        Lie { quarter: 3, flush: true },
    ];
}

/// How the body `id` lies. A corpse from before bodies lay along their cells
/// reads as the first [`Lie`] -- head along +x, across the middle -- which is a
/// body somebody can find and open, if not one that chose its ground.
pub fn lie_of(id: BlockId) -> Lie {
    Lie {
        quarter: ((id >> WOOD_LOW_SHIFT) & 0b11) as u8,
        flush: id & WOOD_HIGH_BIT != 0,
    }
}

/// `id` lying `lie`.
pub fn with_lie(id: BlockId, lie: Lie) -> BlockId {
    let bits = (BlockId::from(lie.quarter & 0b11) << WOOD_LOW_SHIFT) | if lie.flush { WOOD_HIGH_BIT } else { 0 };
    (id & !LIE_MASK) | bits
}

/// Is `id` a body that lies along its cell -- a corpse, not bones. The bones
/// (`types::BLOCK_REMAINS`) are drawn in the chunk mesh, in their cell, and
/// keep the cell's box.
pub fn lies_along(id: BlockId) -> bool {
    block_kind(id) == BLOCK_CORPSE
}

/// The yaw of a body lying `lie`, in radians.
pub fn lie_yaw(lie: Lie) -> f32 {
    f32::from(lie.quarter) * std::f32::consts::FRAC_PI_2
}

/// [`FIGURE`] turned to `lie`'s quarter, still about the feet.
fn turned(lie: Lie) -> ([f32; 3], [f32; 3]) {
    let (min, max) = FIGURE;
    // A quarter turn takes (x, z) to (-z, x): +x, the head, to +z.
    let (x0, x1, z0, z1) = match lie.quarter & 3 {
        0 => (min[0], max[0], min[2], max[2]),
        1 => (-max[2], -min[2], min[0], max[0]),
        2 => (-max[0], -min[0], -max[2], -min[2]),
        _ => (min[2], max[2], -max[0], -min[0]),
    };
    ([x0, min[1], z0], [x1, max[1], z1])
}

/// Where in its cell the figure's feet go, from the cell's corner on its
/// floor: across the middle, or the feet end against the back wall, and the
/// lowest point of the figure on the floor.
pub fn lie_feet(lie: Lie) -> [f32; 3] {
    let (min, max) = turned(lie);
    let middle = |axis: usize| 0.5 - (min[axis] + max[axis]) * 0.5;
    let (mut x, mut z) = (middle(0), middle(2));
    if lie.flush {
        match lie.quarter & 3 {
            0 => x = -min[0],
            1 => z = -min[2],
            2 => x = 1.0 - max[0],
            _ => z = 1.0 - max[2],
        }
    }
    [x, -FIGURE.0[1], z]
}

/// The box a body lying `lie` fills, from its cell's corner on its floor: the
/// figure's, wherever in and out of the cell the figure lies.
pub fn lie_box(lie: Lie) -> ([f32; 3], [f32; 3]) {
    let (min, max) = turned(lie);
    let feet = lie_feet(lie);
    (
        [feet[0] + min[0], 0.0, feet[2] + min[2]],
        [feet[0] + max[0], FIGURE.1[1] - FIGURE.0[1], feet[2] + max[2]],
    )
}

/// What is under one column of a body's footprint, against the floor of the
/// body's own cell. See [`ground_round`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ground {
    /// Ground to lie on, this far up from the cell's floor -- nought or
    /// below: a lip a quarter down is -0.25, a hole with nothing in it -1.
    Floor(f32),
    /// Something standing at the body's height, its top this far up: a wall,
    /// or a lip higher than the body's cell floor.
    Wall(f32),
}

/// Every column a body lying `lie` is over, as its offset from the body's
/// cell and how much of the footprint is over it. A sliver at the edge of a
/// column does not hold a body up or count against it.
fn columns(lie: Lie) -> impl Iterator<Item = (i32, i32, f32)> {
    let (min, max) = lie_box(lie);
    let over = move |lo: f32, hi: f32, at: i32| (hi.min(at as f32 + 1.0) - lo.max(at as f32)).max(0.0);
    (-2..=2)
        .flat_map(|dx| (-2..=2).map(move |dz| (dx, dz)))
        .map(move |(dx, dz)| (dx, dz, over(min[0], max[0], dx) * over(min[2], max[2], dz)))
        .filter(|&(_, _, area)| area > 0.02)
}

/// **How far under its cell's floor a body lying `lie` rests**: on the highest
/// ground under it, the way anything stiff lies -- across a dip a quarter deep
/// on the two rims, not down in it with its head in the turf.
///
/// "Без проваливания": a body is longer than its cell, and laid on its own
/// cell's lip (`types::standing_drop`) the part of it out over higher ground
/// went into that ground. On the highest it hangs over the lower instead,
/// which is what a body does. A wall is not ground: [`choose`] keeps a body out
/// of walls, and one it could not keep out lies on its own cell.
pub fn rest_drop(lie: Lie, ground: impl Fn(i32, i32) -> Ground) -> f32 {
    let highest = columns(lie)
        .filter_map(|(dx, dz, _)| match ground(dx, dz) {
            Ground::Floor(at) => Some(at.min(0.0)),
            Ground::Wall(_) => None,
        })
        .fold(f32::MIN, f32::max);
    // Its own column is under it whatever the rest say.
    let own = match ground(0, 0) {
        Ground::Floor(at) => at.min(0.0),
        Ground::Wall(_) => 0.0,
    };
    -highest.max(own)
}

/// **The box a body lying `lie` is walked into and stood on**: the figure's
/// footprint, every bit as long and as wide as the figure ([`lie_box`]), and
/// half a cell high -- the torso, the head on its cheek standing a hand
/// prouder.
///
/// **Not the figure's whole height, and that is the one place the box is not
/// the figure.** Two thirds of a block is over a step
/// (`geometry::PLAYER_STEP_HEIGHT`): a body lying along a tunnel two high is
/// then a thing a player can neither step over nor climb onto under the roof,
/// and a friend's body across a cave mouth is a door that cannot be opened
/// without spilling them. Half a cell is the bag's height, the one a player
/// steps onto and over (`what_can_be_stepped_over_is_a_short_and_deliberate_list`).
/// The outline and the aim are the whole figure ([`lie_box`]); what is left
/// over is a cheek a few fingers into the boot of somebody standing on it.
pub fn lie_collider(lie: Lie) -> ([f32; 3], [f32; 3]) {
    let (min, mut max) = lie_box(lie);
    max[1] = max[1].min(STOOD_ON);
    (min, max)
}

/// How high a body is stood on: the bag's half a cell. See [`lie_collider`].
pub const STOOD_ON: f32 = 0.5;

/// **Which way a body lies down**, given the way the player faced and the
/// ground round the cell (`ground(dx, dz)`, [`ground_round`]).
///
/// **The least of it in a wall, then the least of it hanging, then the nearest
/// to the way they faced.** A body rests on the highest ground under it
/// ([`rest_drop`]), so nothing is ever *in* the ground -- but a wall still
/// stands at its height, and is priced at twice a figure hanging over a step:
/// both are wrong, and of the two, a head in the stone is the one a player
/// calls broken. Each is priced by how much of the figure's footprint is over
/// that column, so a hand over a step is cheaper than a chest. Across the
/// middle before the feet against a wall, other things equal: it is where the
/// player was.
pub fn choose(yaw: f32, ground: impl Fn(i32, i32) -> Ground) -> Lie {
    let mut best = (f32::MAX, Lie::ALL[0]);
    for lie in Lie::ALL {
        let rests = -rest_drop(lie, &ground);
        let mut cost = 0.0;
        for (dx, dz, area) in columns(lie) {
            cost += area
                * match ground(dx, dz) {
                    Ground::Wall(top) => 2.0 * (top - rests).clamp(0.0, 1.0),
                    Ground::Floor(at) => (rests - at).clamp(0.0, 1.0),
                };
        }
        // Ties to the way they faced, and to the middle.
        let turn = (yaw - lie_yaw(lie)).rem_euclid(std::f32::consts::TAU);
        let turn = turn.min(std::f32::consts::TAU - turn);
        cost += turn * 1e-3 + if lie.flush { 1e-2 } else { 0.0 };
        if cost < best.0 {
            best = (cost, lie);
        }
    }
    best.1
}

/// [`choose`]'s and [`rest_drop`]'s `ground`, read off the world round a
/// body's cell: `near(dx, dy, dz)` is the block at that offset from the cell.
///
/// A column whose cell at the body's height holds something solid is a
/// [`Ground::Wall`] as high as its top -- a lip three quarters high, a stone a
/// whole block. One whose cell is open is the drop under it
/// (`types::standing_drop`): a lip under it, a slab, the full ground; or a
/// whole block down for nothing to lie on (air, water). The body's own column
/// with nothing under it is its cell's floor -- where a body that found no
/// floor (`corpse_cell`) has always been.
pub fn ground_round(near: impl Fn(i32, i32, i32) -> BlockId) -> impl Fn(i32, i32) -> Ground {
    use crate::types::{is_collidable, standing_drop};
    move |dx, dz| {
        let here = near(dx, 0, dz);
        if (dx, dz) != (0, 0) && is_collidable(here) && !lies_along(here) {
            // A thing hanging from the top of its cell -- a stalactite -- is
            // no wall at a body's height.
            if let Some((min, max)) = crate::geometry::block_box(here, 0, 0, 0) {
                if min[1] < 0.5 && max[1] > 0.0 {
                    return Ground::Wall(max[1]);
                }
            }
        }
        let missing = if (dx, dz) == (0, 0) { 0.0 } else { 1.0 };
        Ground::Floor(-standing_drop(near(dx, -1, dz)).unwrap_or(missing))
    }
}

/// [`choose`] over [`ground_round`], and the corpse to write.
pub fn laid_down(yaw: f32, near: impl Fn(i32, i32, i32) -> BlockId) -> BlockId {
    with_lie(BLOCK_CORPSE, choose(yaw, ground_round(near)))
}
/// **The body a point on the ground is over**, if any: the top of the box of
/// a body lying out of its own cell into `(x, z)`'s, read off the cells round
/// it at height `y`. `look` answers the block at a cell and `drop` how far a
/// body in it lies under its floor (`geometry::standing_rest`). Asked by the
/// server's footing, which looks at the cell under the feet and would call a
/// player standing on a body's legs, out over the next cell, a player standing
/// on air.
pub fn body_under(
    (x, z): (f64, f64),
    y: i32,
    look: impl Fn(i32, i32, i32) -> Option<BlockId>,
    drop: impl Fn(i32, i32, i32, BlockId) -> f32,
) -> Option<f32> {
    let (cx, cz) = (x.floor() as i32, z.floor() as i32);
    let mut top: Option<f32> = None;
    for bx in cx - 2..=cx + 2 {
        for bz in cz - 2..=cz + 2 {
            let Some(block) = look(bx, y, bz).filter(|&b| lies_along(b)) else { continue };
            let (min, max) = lie_collider(lie_of(block));
            let (px, pz) = ((x - f64::from(bx)) as f32, (z - f64::from(bz)) as f32);
            if (min[0]..=max[0]).contains(&px) && (min[2]..=max[2]).contains(&pz) {
                let at = y as f32 + max[1] - drop(bx, y, bz, block);
                top = Some(top.map_or(at, |t: f32| t.max(at)));
            }
        }
    }
    top
}

#[cfg(test)]
#[path = "corpse_tests.rs"]
mod tests;
