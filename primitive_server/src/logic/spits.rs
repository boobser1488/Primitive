//! The heat each side of every piece on a spit has had, on the server.
//!
//! Which piece is on a spit and which side faces the fire are in its block
//! id (`primitive_shared::spit`); how far each side is roasted is not --
//! four numbers that change every tick have no place in an id. It lives
//! here, in memory and **not saved**, for the mortar's reason
//! (`logic::mortars`): a restart costs a roast's few minutes and leaves the
//! meat on the spit, raw, to be roasted again.
//!
//! A spit is in this table from the moment a piece goes on it or it is
//! turned, and out of it when the piece comes off or the spit goes. A spit
//! loaded before a restart is not in it until a hand turns it -- and a spit
//! nobody touches is a piece nobody is roasting, which is what it would be
//! over a fire left alone anyway, a side down to the coals.

use std::collections::HashMap;

use primitive_shared::spit::Sides;

type Cell = (i32, i32, i32);

/// How often the heat on a spit is told to everybody near while it roasts,
/// in seconds: often enough that a side is seen to brown as it does, and no
/// more -- the colour moves a step in a quarter of a minute at the fastest.
pub const TOLD_EVERY_SECONDS: f32 = 1.0;

/// Every spit with a piece on it being roasted, by its cell.
#[derive(Default)]
pub struct Spits {
    roasts: HashMap<Cell, Roast>,
}

#[derive(Clone, Copy, Default)]
struct Roast {
    sides: Sides,
    /// Seconds since the heat was last told.
    untold: f32,
    /// How old the piece was when it went on (`food::rot_stage`), so that
    /// one taken off raw is that old still (`spit::off_the_spit`). `None`
    /// for a spit this table met only at a turn -- loaded before a restart
    /// -- whose age only the id's `spit::STALE` can speak for.
    stage: Option<u8>,
}

impl Spits {
    pub fn new() -> Self {
        Self::default()
    }

    /// A piece went on, or a spit was turned that this table did not have:
    /// it is roasting from here on, from what it has (nothing, for a piece
    /// just put on).
    pub fn start(&mut self, at: Cell) {
        self.roasts.entry(at).or_default();
    }

    /// A piece `stage` old went on the spit at `at`: roasting from nothing.
    pub fn put(&mut self, at: Cell, stage: u8) {
        self.roasts.insert(at, Roast { stage: Some(stage), ..Roast::default() });
    }

    /// How old the piece at `at` was when it went on, if this table saw it go
    /// on.
    pub fn stage(&self, at: Cell) -> Option<u8> {
        self.roasts.get(&at).and_then(|r| r.stage)
    }

    /// The piece came off or the spit is gone.
    pub fn forget(&mut self, at: Cell) -> Option<Sides> {
        self.roasts.remove(&at).map(|r| r.sides)
    }

    /// The heat each side at `at` has had.
    pub fn sides(&self, at: Cell) -> Sides {
        self.roasts.get(&at).map_or([0.0; 4], |r| r.sides)
    }

    /// Every spit being roasted.
    pub fn cells(&self) -> Vec<Cell> {
        self.roasts.keys().copied().collect()
    }

    /// `seconds` over a fire of `heat` with side `down` to it, at `at`.
    /// Answers whether it is time to tell everybody near
    /// ([`TOLD_EVERY_SECONDS`]).
    pub fn roast(&mut self, at: Cell, down: u8, heat: f32, seconds: f32) -> bool {
        let Some(r) = self.roasts.get_mut(&at) else { return false };
        primitive_shared::spit::roast(&mut r.sides, down, heat, seconds);
        r.untold += seconds;
        if r.untold >= TOLD_EVERY_SECONDS {
            r.untold = 0.0;
            true
        } else {
            false
        }
    }
}

/// The heat on four sides as the wire carries it: each side's share of the
/// heat that chars it, in 255ths, so a client colours a side without
/// knowing what the piece is (`ServerMessage::Roasting`).
pub fn told(piece: usize, sides: &Sides) -> [u8; 4] {
    let charred = primitive_shared::spit::PIECES[piece].charred();
    sides.map(|h| ((h / charred).clamp(0.0, 1.0) * 255.0).round() as u8)
}

#[cfg(test)]
#[path = "spits_tests.rs"]
mod tests;
