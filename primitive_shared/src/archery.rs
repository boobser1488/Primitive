//! How an arrow flies: the arc, the drag, the wind, and what stops it.
//!
//! ## One flight on both sides
//!
//! The server flies every arrow and decides what it hits; the client that
//! loosed it flies its own copy at once, so the arrow leaves the string on
//! the frame the fingers open rather than a round trip later, and every
//! other client flies the copy the server tells it about. Three copies of
//! one flight agree only if they are *the same arithmetic*, so it is here,
//! in fixed steps of [`STEP`] that do not care what rate the caller ticks
//! at: a server at twenty ticks a second and a client at a hundred and
//! forty frames take exactly the same steps through the air and arrive at
//! the same place.
//!
//! ## Why there is wind in it
//!
//! The world has a wind (`raft::wind`) that both sides already work out
//! from the clock and the weather, with nothing on the wire. A sail and the
//! rain lean with it; an arrow that did not would be the one thing in the
//! air that ignored it -- and a long shot across a clearing in a storm
//! should be a shot the player aims *upwind* of the deer. At thirty blocks
//! in a full storm an arrow drifts about a block and a half; on a still day
//! it goes where it was pointed.
//!
//! ## What stops it
//!
//! A cell the world calls collidable (`types::is_collidable`). **Foliage is
//! not**, and that is kept on purpose: an arrow goes through a bush the way
//! a person does, and a hunter shooting at a deer half in a thicket is
//! shooting at the deer. What an arrow hits among the living is the
//! caller's question -- the server's -- because the bodies are the server's.

use crate::types::BlockId;

/// Blocks a second squared the arrow falls by.
///
/// **Less than a body's**, and not because arrows fall slower: an arrow's
/// real flight is fast enough that its drop over thirty metres is a hand's
/// breadth, which on a screen is no arc at all. Fifteen draws a curve the
/// eye can follow at the distances a player actually shoots at -- two
/// blocks of drop at twenty blocks from a simple bow -- which is the curve
/// that makes range a thing to judge.
pub const GRAVITY: f32 = 15.0;

/// The share of its speed an arrow loses a second to the air.
///
/// Small: an arrow is built not to lose speed. What it buys is a flight
/// that bends down more at the end than at the start, which is what a
/// long shot looks like.
pub const DRAG: f32 = 0.12;

/// Blocks a second squared the wind pushes an arrow at full strength
/// (`raft::Wind::strength` of one, a storm), across its flight.
pub const WIND_PUSH: f32 = 4.0;

/// The fixed step the flight is integrated in, in seconds.
pub const STEP: f32 = 1.0 / 60.0;

/// How long an arrow may fly before it is given up on, in seconds.
///
/// **Twenty, and it was four**, on the reasoning that "a simple bow's
/// highest arc comes down in under three" -- which is true of the arc
/// that goes furthest and false of the one that goes highest. An arrow
/// loosed straight up from a simple bow is in the air for 4.4 seconds and
/// from a composite one for 5.7, so every shot at the sky was given up on
/// at the top of its fall and vanished in the air on both sides at once:
/// "стрелы исчезают в воздухе если выстрелить над собой". Twenty covers
/// the strongest bow shot straight up from the top of the world and
/// falling to the bottom of it (about eleven); what stops an arrow that
/// will never meet anything is [`FLOOR`], not this.
///
/// A server that flew an arrow for ever would still be carrying every
/// arrow ever shot into the void, so there is a bound -- it is just one
/// no real flight reaches.
pub const LONGEST_FLIGHT: f32 = 20.0;

/// Below this height there is nothing for an arrow to stop in: the bottom
/// of the world. An arrow that falls past it is lost there and then, which
/// is what used to give up on the arrow shot off a cliff over nothing --
/// the job [`LONGEST_FLIGHT`] did badly by also giving up on arrows still
/// on their way back down.
pub const FLOOR: f64 = 0.0;

/// How far in front of the eye an arrow starts, in blocks.
///
/// Past the bow in the hand, so the first step does not begin inside the
/// archer; not so far that a shot at a wall a step away starts behind it.
pub const NOCK_AHEAD: f32 = 0.45;

/// How deep the point goes into what it hits, in blocks.
pub const BITES_IN: f32 = 0.12;

/// An arrow in the air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flight {
    /// Where the point is.
    pub at: (f64, f64, f64),
    /// Blocks a second.
    pub velocity: (f32, f32, f32),
    /// Seconds in the air, in whole steps taken.
    pub age: f32,
    /// Seconds the flight has been asked to cover. Steps are taken while
    /// the next one ends inside this, so what is left over from one call is
    /// carried to the next rather than lost -- a client ticking faster than
    /// a step would otherwise never take one.
    pub clock: f32,
}

/// What a step of flight ran into.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Landed<T> {
    /// A cell of the world: the cell, and where the point came to rest in it.
    Block { cell: (i32, i32, i32), at: (f64, f64, f64) },
    /// Something the caller's `strikes` said was in the way, and where.
    Body { what: T, at: (f64, f64, f64) },
    /// Fell out of the bottom of the world, or flew [`LONGEST_FLIGHT`]
    /// without meeting anything.
    Lost,
}

impl Flight {
    /// An arrow leaving a bow: from in front of the `eye`, along `dir`, at
    /// `speed` blocks a second.
    pub fn loose(eye: (f64, f64, f64), dir: (f32, f32, f32), speed: f32) -> Option<Flight> {
        let length = (dir.0 * dir.0 + dir.1 * dir.1 + dir.2 * dir.2).sqrt();
        if !length.is_finite() || length < 1e-6 || !speed.is_finite() || speed <= 0.0 {
            return None;
        }
        let d = (dir.0 / length, dir.1 / length, dir.2 / length);
        Some(Flight {
            at: (
                eye.0 + f64::from(d.0 * NOCK_AHEAD),
                eye.1 + f64::from(d.1 * NOCK_AHEAD),
                eye.2 + f64::from(d.2 * NOCK_AHEAD),
            ),
            velocity: (d.0 * speed, d.1 * speed, d.2 * speed),
            age: 0.0,
            clock: 0.0,
        })
    }

    /// How fast it is going, in blocks a second.
    pub fn speed(&self) -> f32 {
        let (x, y, z) = self.velocity;
        (x * x + y * y + z * z).sqrt()
    }

    /// One fixed step of air, and nothing else: the velocity after gravity,
    /// drag and wind, and the point moved along it. `wind` is
    /// `raft::Wind::vector` -- (x, z), scaled by its strength.
    fn step(&mut self, wind: (f32, f32)) {
        let (mut vx, mut vy, mut vz) = self.velocity;
        let keep = 1.0 - DRAG * STEP;
        vx = (vx + wind.0 * WIND_PUSH * STEP) * keep;
        vz = (vz + wind.1 * WIND_PUSH * STEP) * keep;
        vy = (vy - GRAVITY * STEP) * keep;
        self.velocity = (vx, vy, vz);
        self.at = (
            self.at.0 + f64::from(vx * STEP),
            self.at.1 + f64::from(vy * STEP),
            self.at.2 + f64::from(vz * STEP),
        );
        self.age += STEP;
    }

    /// Flies `dt` seconds further, stopping at the first thing in the way.
    ///
    /// **Whole steps only**: the steps due are the ones whose end falls in
    /// `(age, age + dt]` on the arrow's own clock, so the same flight flown
    /// in one call of a second and in sixty calls of a sixtieth ends in the
    /// same place. `block_at` is the world; `strikes` is asked of each
    /// step's segment, from and to, and answers what it meets and where
    /// along the segment (0..1) -- the bodies the caller knows about.
    pub fn fly<T>(
        &mut self,
        dt: f32,
        wind: (f32, f32),
        block_at: impl Fn(i32, i32, i32) -> Option<BlockId>,
        mut strikes: impl FnMut((f64, f64, f64), (f64, f64, f64)) -> Option<(T, f32)>,
    ) -> Option<Landed<T>> {
        if !dt.is_finite() || dt <= 0.0 {
            return None;
        }
        let wind = if wind.0.is_finite() && wind.1.is_finite() { wind } else { (0.0, 0.0) };
        self.clock += dt;
        // A step is due while the next step's end is still inside the
        // time asked for; the small allowance is for the float sum, so a
        // second flown in sixtieths is sixty steps and not fifty-nine.
        while self.age + STEP <= self.clock + 1e-5 {
            let from = self.at;
            self.step(wind);
            let to = self.at;
            let body = strikes(from, to);
            let block = first_block(from, to, &block_at);
            match (body, block) {
                (Some((what, t)), Some((bt, _))) if t <= bt => {
                    return Some(Landed::Body { what, at: along(from, to, t) });
                }
                (Some((what, t)), None) => return Some(Landed::Body { what, at: along(from, to, t) }),
                (_, Some((t, cell))) => {
                    // Into the cell by the bite, along the flight.
                    let speed = self.speed().max(1e-3);
                    let at = along(from, to, t);
                    let bite = f64::from(BITES_IN / speed);
                    let at = (
                        at.0 + f64::from(self.velocity.0) * bite,
                        at.1 + f64::from(self.velocity.1) * bite,
                        at.2 + f64::from(self.velocity.2) * bite,
                    );
                    self.at = at;
                    return Some(Landed::Block { cell, at });
                }
                (None, None) => {}
            }
            if self.age >= LONGEST_FLIGHT || self.at.1 < FLOOR {
                return Some(Landed::Lost);
            }
        }
        None
    }
}

/// The point `t` of the way from `a` to `b`.
fn along(a: (f64, f64, f64), b: (f64, f64, f64), t: f32) -> (f64, f64, f64) {
    let t = f64::from(t.clamp(0.0, 1.0));
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

/// The first collidable cell a segment enters, and how far along it (0..1).
///
/// The standard grid walk, the one `physics::raycast_block` does for the
/// crosshair: every cell the segment passes through, in order, once. The
/// cell the segment *starts* in counts only if something else put the
/// arrow there -- an arrow does not stop in the air it was already in.
pub fn first_block(
    from: (f64, f64, f64),
    to: (f64, f64, f64),
    block_at: &impl Fn(i32, i32, i32) -> Option<BlockId>,
) -> Option<(f32, (i32, i32, i32))> {
    let d = [(to.0 - from.0), (to.1 - from.1), (to.2 - from.2)];
    let o = [from.0, from.1, from.2];
    let mut cell = [o[0].floor() as i64, o[1].floor() as i64, o[2].floor() as i64];
    let stops = |c: [i64; 3]| {
        let (x, y, z) = (c[0] as i32, c[1] as i32, c[2] as i32);
        block_at(x, y, z).is_some_and(crate::types::is_collidable)
    };
    if stops(cell) {
        return Some((0.0, (cell[0] as i32, cell[1] as i32, cell[2] as i32)));
    }
    let mut step = [0i64; 3];
    let mut delta = [f64::INFINITY; 3];
    let mut next = [f64::INFINITY; 3];
    for axis in 0..3 {
        if d[axis] > 0.0 {
            step[axis] = 1;
            delta[axis] = 1.0 / d[axis];
            next[axis] = ((cell[axis] + 1) as f64 - o[axis]) / d[axis];
        } else if d[axis] < 0.0 {
            step[axis] = -1;
            delta[axis] = -1.0 / d[axis];
            next[axis] = (cell[axis] as f64 - o[axis]) / d[axis];
        }
    }
    // A segment of a sixtieth of a second at the fastest bow crosses under
    // a block; the bound is for a nonsense segment, not a real one.
    for _ in 0..64 {
        let axis = if next[0] <= next[1] && next[0] <= next[2] {
            0
        } else if next[1] <= next[2] {
            1
        } else {
            2
        };
        let t = next[axis];
        if !t.is_finite() || t > 1.0 {
            return None;
        }
        cell[axis] += step[axis];
        next[axis] += delta[axis];
        if stops(cell) {
            return Some((t as f32, (cell[0] as i32, cell[1] as i32, cell[2] as i32)));
        }
    }
    None
}

/// Where a segment first meets an axis-aligned box, as a share of the
/// segment (0..1), if it does. For the bodies a caller's `strikes` looks
/// through: `lo` and `hi` are the box's corners.
pub fn segment_meets_box(
    from: (f64, f64, f64),
    to: (f64, f64, f64),
    lo: (f64, f64, f64),
    hi: (f64, f64, f64),
) -> Option<f32> {
    let o = [from.0, from.1, from.2];
    let d = [to.0 - from.0, to.1 - from.1, to.2 - from.2];
    let (lo, hi) = ([lo.0, lo.1, lo.2], [hi.0, hi.1, hi.2]);
    let (mut enter, mut leave) = (0.0f64, 1.0f64);
    for axis in 0..3 {
        if d[axis].abs() < 1e-12 {
            if o[axis] < lo[axis] || o[axis] > hi[axis] {
                return None;
            }
            continue;
        }
        let (mut near, mut far) = ((lo[axis] - o[axis]) / d[axis], (hi[axis] - o[axis]) / d[axis]);
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        enter = enter.max(near);
        leave = leave.min(far);
        if enter > leave {
            return None;
        }
    }
    Some(enter as f32)
}

/// ...and the same for a box turned about the vertical by `yaw` -- an
/// animal's, whose half-extents are (across, up, along) about its middle.
pub fn segment_meets_turned_box(
    from: (f64, f64, f64),
    to: (f64, f64, f64),
    centre: (f64, f64, f64),
    yaw: f32,
    half: (f32, f32, f32),
) -> Option<f32> {
    let (sin, cos) = (-yaw).sin_cos();
    let local = |p: (f64, f64, f64)| {
        let (x, y, z) = ((p.0 - centre.0) as f32, (p.1 - centre.1) as f32, (p.2 - centre.2) as f32);
        (f64::from(x * cos - z * sin), f64::from(y), f64::from(x * sin + z * cos))
    };
    let (across, up, along) = half;
    segment_meets_box(
        local(from),
        local(to),
        (-f64::from(along), -f64::from(up), -f64::from(across)),
        (f64::from(along), f64::from(up), f64::from(across)),
    )
}

#[cfg(test)]
#[path = "archery_tests.rs"]
mod tests;
