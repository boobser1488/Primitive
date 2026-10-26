//! **A body on a sheet of ice**: what presses on it, and what breaks.
//!
//! The rule is `ice::gives_way` and the numbers are `ice::capacity_kg`; this
//! is the part that knows where a body's weight comes down. A player is
//! weighed here, off the server's own pack and armour (a client has nothing
//! to assert), and so is anything else that can say how heavy it is and where
//! it stands -- see `press`.
//!
//! ## What a body presses with
//!
//! Three things, and the same sheet answers each differently
//! (`ice::landing_factor`, `ice::JUMP_FACTOR`):
//!
//! * **standing** -- the weight, which is what a walker is to a sheet;
//! * **pushing off** -- a jump is a leg driving the body up, and the sheet
//!   takes the push as well as the weight;
//! * **landing**, from as many blocks as it came down, which is the heaviest
//!   a body is.
//!
//! **A body is weighed at the cells its feet cover**, up to four, each at its
//! whole weight: a sheet a body stands across the edge of is not shared with
//! the next one, because the next one is as thin as it is likely to be and a
//! rule that halved the weight over a boundary would be a hole a player can
//! stand on the line of.
//!
//! ## What breaks with it
//!
//! The cell, into water -- the cell is a full cell of water again, which is
//! what a sheet is (`ice`) -- **and the thin sheets beside it, one ring**: a
//! crack runs. The ring breaks only where the sheet is as weak as
//! [`ice::CRACK_SHARE`] of the force would make it, so a thick sheet stops a
//! crack that a thin one lets through and a hole in the first night's ice is
//! wider than a boot and nowhere near the shore.
//!
//! Rejected: **a delay, a crack heard and a second to get off.** It is the
//! realistic one and it is a chore: standing still is the one thing a player
//! cannot be asked to do on the ice they have just heard, and the rule would
//! have had a timer in the body for something the sheet's thickness already
//! tells them.
//! Rejected: **a roll.** See `ice`: a player reads thickness, not luck.

use std::sync::Arc;

use primitive_shared::fluid;
use primitive_shared::ice;
use primitive_shared::protocol::BlockChange;

use crate::logic::falling::BlockWorld;

/// How a body is pressing on the ice under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Press {
    /// At rest, or walking: the weight.
    Standing,
    /// Pushing off to jump.
    PushingOff,
    /// Coming down from this many blocks.
    Landing(f32),
}

impl Press {
    /// How many times its weight a body of this kind presses.
    pub fn factor(self) -> f32 {
        match self {
            Press::Standing => 1.0,
            Press::PushingOff => ice::JUMP_FACTOR,
            Press::Landing(blocks) => ice::landing_factor(blocks),
        }
    }
}

/// How a thing of `mass_kg` presses on the ice it is on, in kilograms of
/// force.
pub fn force_kg(mass_kg: f32, press: Press) -> f32 {
    mass_kg.max(0.0) * press.factor()
}

/// The sheets under a footprint `half` either side of `feet`'s column that
/// give way under `force_kg`, written as water -- and the thinner sheets
/// beside them that the crack runs into. Returns what changed, empty when
/// nothing was on a sheet or the sheet held.
///
/// **The cell under the feet** is the one whose top is at the feet: a body
/// standing on a sheet has its feet at the top of the cell, and a body
/// standing in a cell of it has fallen into what is not a sheet any more.
pub fn break_under(world: &dyn BlockWorld, feet: (f64, f64, f64), half: f64, force_kg: f32) -> Vec<BlockChange> {
    let y = (feet.1 - 0.02).floor() as i32;
    let (x0, x1) = ((feet.0 - half).floor() as i32, (feet.0 + half).floor() as i32);
    let (z0, z1) = ((feet.2 - half).floor() as i32, (feet.2 + half).floor() as i32);
    let mut broken: Vec<(i32, i32)> = Vec::new();
    for x in x0..=x1 {
        for z in z0..=z1 {
            let Some(block) = world.block(x, y, z) else {
                continue;
            };
            if !ice::is_sheet(block) {
                continue;
            }
            if ice::eighths(block).is_some_and(|t| ice::gives_way(t, force_kg)) {
                broken.push((x, z));
            }
        }
    }
    if broken.is_empty() {
        return Vec::new();
    }
    // The ring: every sheet beside a broken one that the crack's share of
    // the force would break as well.
    let cracking = force_kg * ice::CRACK_SHARE;
    let mut ring = Vec::new();
    for &(bx, bz) in &broken {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let cell = (bx + dx, bz + dz);
                if broken.contains(&cell) || ring.contains(&cell) {
                    continue;
                }
                let Some(block) = world.block(cell.0, y, cell.1) else {
                    continue;
                };
                if ice::is_sheet(block) && ice::eighths(block).is_some_and(|t| ice::gives_way(t, cracking)) {
                    ring.push(cell);
                }
            }
        }
    }
    let water = fluid::with_depth(fluid::SOURCE_DEPTH);
    broken
        .into_iter()
        .chain(ring)
        .map(|(x, z)| {
            world.set(x, y, z, water);
            BlockChange { global_x: x, global_y: y, global_z: z, block_id: water }
        })
        .collect()
}

/// A body of `mass_kg` at `feet` presses on the ice under it as `press`: what
/// gives way is written, told to every mechanic and every client, and heard.
/// True if anything did.
///
/// **The one place a body meets a sheet**, called for a player on every
/// accepted transform that has them on the ground (a read of one to four
/// cells and nothing else when there is no sheet there), and the same call
/// is what anything else on the server that can be weighed would make.
pub(crate) fn weigh(ctx: &Arc<crate::Context>, feet: (f64, f64, f64), mass_kg: f32, press: Press) -> bool {
    let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
    let changes = break_under(&*ctx.world, feet, half, force_kg(mass_kg, press));
    if changes.is_empty() {
        return false;
    }
    for change in &changes {
        crate::notify_mechanics(ctx, change.global_x, change.global_y, change.global_z);
    }
    let at = (feet.0, feet.1, feet.2);
    crate::broadcast_ice_cracked(ctx, at);
    crate::broadcast_changes(ctx, changes);
    true
}

#[cfg(test)]
#[path = "thin_ice_tests.rs"]
mod tests;
