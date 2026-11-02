//! Icicles: ice hung under the edges of roofs and overhangs in a frost, and
//! the spring taking them back.
//!
//! ## What this is for
//!
//! The owner asked for the cave's dripstone "в других местах" too, and the
//! dripstone of the open air is ice: meltwater running off a snowy roof, or
//! the spray of a waterfall, freezing as it drips. A winter camp under an
//! overhang grows a fringe of them; a waterfall in a frost is hung with
//! them. They are the season written on the buildings, the way the snow is
//! written on the ground (`snowfall`) -- and they say *water was here*: an
//! overhang hung with icicles in a bare, cold valley has snow on its top or
//! a spring beside it.
//!
//! ## Where they grow
//!
//! **Under an eave**: an air cell with a whole roof over it
//! (`types::can_grow_on`, the icicle's row) beside a column open to the
//! sky -- the edge of a roof, of an overhang, of a cave mouth. Found by
//! walking down an open column and looking sideways from every air cell of
//! it, which is the one walk that meets the underside of an edge from
//! outside.
//!
//! **Only where there is water to freeze**: snow lying on the roof over the
//! eave (`dig::snow_eighths`, the cover), or water within two cells of it --
//! the spray of a fall, the lip of a pool. A bare cold rock in a dry frost
//! grows nothing; real ice needs the drip.
//!
//! **Only while the air makes snow** -- the season's line
//! (`season::falls_as_snow_with_swing`), the same the snowfall lays by, so
//! icicles come with the first snow and go with the thaw.
//!
//! ## How they grow and go
//!
//! A step a visit, one visit in [`GROW_ODDS`]: nothing, the smallest tip,
//! the middle one, the largest -- so a fringe fills in over a few minutes of
//! a frost, unevenly, rather than appearing whole. A thaw takes them back a
//! size a visit, every visit in the sun and one in [`SHADE_ODDS`] out of
//! it, as the snow goes. Never a column: an icicle is one cell
//! (`dripstone::sized`), because two cells of ice hung one from another
//! would need ice to hold ice, and an icicle a cell long is already as long
//! as a body.
//!
//! **Broken by hand in a moment and gone in the hand** (the row), so a door
//! hung with them is cleared with a sweep -- and grows them back by the next
//! frost if the snow is still on the roof.
//!
//! ## What it costs
//!
//! The snowfall's shape at a quarter of its size: a pass every
//! [`INTERVAL`] seconds, a fixed handful of random columns round each
//! player, a ceiling on columns and changes for everybody together.
//!
//! Rejected: **icicles in the generator.** A chunk is generated once for
//! every season, and an icicle generated in July would hang in July.

use primitive_shared::dig::snow_eighths;
use primitive_shared::dripstone::{is_icicle, size, sized};
use primitive_shared::protocol::BlockChange;
use primitive_shared::season;
use primitive_shared::types::{can_grow_on, is_liquid, BlockId, BLOCK_AIR, BLOCK_ICICLE, BLOCK_SNOW_COVER};

use crate::logic::falling::BlockWorld;
use crate::logic::rng::Rng;

/// Seconds between passes: twice the snowfall's, because an icicle is a
/// detail on an edge, not a field.
const INTERVAL: f32 = 2.0;

/// How far from a player icicles grow and melt, in blocks.
const RADIUS: i32 = 40;

/// Columns each player's neighbourhood is offered a pass.
const COLUMNS_PER_PLAYER: usize = 96;

/// The most columns one pass walks and cells it changes, for everybody
/// together: the snowfall's ceilings, a quarter of them.
pub const COLUMNS_PER_PASS: usize = 2048;
pub const CHANGES_PER_PASS: usize = 256;

/// How far above and below a player an eave is looked for.
const ABOVE: i32 = 24;
const BELOW: i32 = 16;

/// One visit in this many grows an icicle a step. See the module note.
pub const GROW_ODDS: u32 = 3;

/// Out of the sun a thaw takes a step one visit in this many: the snow's
/// number, for the snow's reason.
const SHADE_ODDS: u32 = 3;

/// How far from an eave water counts as a waterfall's spray.
const SPRAY: i32 = 2;

/// The air must be this far on the warm side of the line to melt them --
/// the snowfall's margin, so an icicle on the line does not grow and melt
/// every pass.
const THAW_MARGIN: f32 = 0.01;

type Cell = (i32, i32, i32);

pub struct Icicles {
    since: f32,
    rng: Rng,
}

impl Default for Icicles {
    fn default() -> Self {
        Self::new()
    }
}

impl Icicles {
    pub fn new() -> Self {
        Self { since: 0.0, rng: Rng::from_clock() }
    }

    /// The same, repeatable, for tests.
    pub fn seeded(seed: u64) -> Self {
        Self { since: 0.0, rng: Rng::seeded(seed) }
    }

    /// Has enough time passed for another pass?
    pub fn due(&mut self, dt: f32) -> bool {
        self.since += dt;
        if self.since < INTERVAL {
            return false;
        }
        self.since = (self.since - INTERVAL).min(INTERVAL);
        true
    }

    /// One pass: grows icicles under the eaves round the players while the
    /// air makes snow and there is water to freeze, melts them while it is
    /// warm. `sunny` is the snowfall's: day and nothing falling.
    pub fn pass(
        &mut self,
        world: &dyn BlockWorld,
        around: &[Cell],
        sunny: bool,
        world_time: f32,
        climate: impl Fn(i32, i32, i32) -> f32,
        latitude: impl Fn(i32) -> Option<f32>,
    ) -> Vec<BlockChange> {
        let mut changed = Vec::new();
        let span = (RADIUS * 2 + 1) as u32;
        let columns = COLUMNS_PER_PLAYER.min(COLUMNS_PER_PASS / around.len().max(1)).max(1);
        'players: for &(px, py, pz) in around {
            for _ in 0..columns {
                if changed.len() >= CHANGES_PER_PASS {
                    break 'players;
                }
                let x = px + self.rng.below(span) as i32 - RADIUS;
                let z = pz + self.rng.below(span) as i32 - RADIUS;
                for eave in eaves(world, x, py, z) {
                    let swing = season::seasonal_swing(latitude(eave.2));
                    let warmth = climate(eave.0, eave.1, eave.2);
                    let here = world.block(eave.0, eave.1, eave.2).unwrap_or(BLOCK_AIR);
                    let next = if !season::falls_as_snow_with_swing(warmth - THAW_MARGIN, world_time, swing) {
                        // The thaw: a size a visit, faster in the sun.
                        if !is_icicle(here) || !(sunny || self.rng.below(SHADE_ODDS) == 0) {
                            continue;
                        }
                        match size(here) {
                            0 => BLOCK_AIR,
                            s => sized(BLOCK_ICICLE, s - 1),
                        }
                    } else if season::falls_as_snow_with_swing(warmth, world_time, swing) && wet(world, eave) {
                        if self.rng.below(GROW_ODDS) != 0 {
                            continue;
                        }
                        match here {
                            BLOCK_AIR => sized(BLOCK_ICICLE, 0),
                            _ if is_icicle(here) && size(here) < 2 => sized(BLOCK_ICICLE, size(here) + 1),
                            _ => continue,
                        }
                    } else {
                        continue;
                    };
                    world.set(eave.0, eave.1, eave.2, next);
                    changed.push(BlockChange { global_x: eave.0, global_y: eave.1, global_z: eave.2, block_id: next });
                }
            }
        }
        changed
    }
}

/// **The eaves an open column looks out at**: walking down from above the
/// player through the column's air, every sideways neighbour that is air or
/// an icicle under a roof that would hold one. The walk stops at the first
/// cell of the column that is not air -- the ground, or a roof of its own,
/// under which it is not the open air's column any more.
fn eaves(world: &dyn BlockWorld, x: i32, py: i32, z: i32) -> Vec<Cell> {
    let top = (py + ABOVE).min(primitive_shared::types::CHUNK_SIZE_Y as i32 - 2);
    let bottom = (py - BELOW).max(1);
    let mut found = Vec::new();
    let mut y = top;
    while y >= bottom {
        match world.block(x, y, z) {
            Some(BLOCK_AIR) => {}
            _ => break,
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (nx, nz) = (x + dx, z + dz);
            let Some(here) = world.block(nx, y, nz) else { continue };
            if here != BLOCK_AIR && !is_icicle(here) {
                continue;
            }
            let Some(roof) = world.block(nx, y + 1, nz) else { continue };
            if can_grow_on(sized(BLOCK_ICICLE, 0), roof) {
                found.push((nx, y, nz));
            }
        }
        y -= 1;
    }
    found
}

/// **Is there water to freeze at this eave?** Snow on the roof over it --
/// the first cell over the roof's solid run, within a few blocks of a
/// thick roof -- or water within [`SPRAY`] of it, the spray of a fall.
fn wet(world: &dyn BlockWorld, (x, y, z): Cell) -> bool {
    let mut up = y + 1;
    while up <= y + 6 {
        match world.block(x, up, z) {
            Some(id) if id == BLOCK_SNOW_COVER || snow_eighths(id).is_some() => return true,
            Some(id) if id == BLOCK_AIR => break,
            Some(_) => up += 1,
            None => break,
        }
    }
    for dy in -SPRAY..=1 {
        for dz in -SPRAY..=SPRAY {
            for dx in -SPRAY..=SPRAY {
                if world.block(x + dx, y + dy, z + dz).is_some_and(|id: BlockId| is_liquid(id)) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "icicles_tests.rs"]
mod tests;
