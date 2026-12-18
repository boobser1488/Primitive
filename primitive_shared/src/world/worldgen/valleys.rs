//! **The valleys the rivers cut, and the lines they run along**, for the
//! `Catchments` edition's two drainage graphs (`catchments`, `trunks`).
//!
//! ## What was asked
//!
//! "Реки чуть доработай, они иногда чуть-чуть как трещины выглядят" -- the
//! owner, at the planet's map. And: a river should arrive with its valley,
//! a gorge in the mountains and a floodplain in the lowland, with the ridges
//! between two valleys being what the water left.
//!
//! ## Why the rivers read as cracks
//!
//! A link of either graph was a ruler line between two lattice nodes, bent
//! only by a warp of the whole country. A warp moves a kink, it does not
//! round it: at every node the line turned by up to a hundred and
//! thirty-five degrees in no distance at all, the turns of the 128- and
//! 512-block lattices showed through, and a tributary met its river along
//! its own link -- square on, or pointing upstream. Lines of one width that
//! zigzag and meet at right angles are what a crack in a glaze is.
//!
//! ## What is drawn now
//!
//! **A channel is a chain of curves, not of segments** (`Piece`). Each node
//! a channel passes through is rounded off by a quadratic curve from the
//! middle of the link into it to the middle of the link out of it, pulled
//! toward the node: the line runs through every midpoint with no turn
//! anywhere, which is the corner cutting of a spline. The pieces belong to
//! the link *into* a node, so **a tributary's last piece ends on the middle
//! of its river's next link, along it**: it comes in at a sharp angle
//! pointing downstream, as real ones do, and never square on. A spring's
//! first half link and the last half into an outlet are straight -- there
//! is nothing on their far side to round them toward.
//!
//! **The valley is cut by the water, from the line out** (`Valley`): a
//! floor, flat for a few channel widths on a lowland and hardly wider than
//! the channel in an upland, and walls rising from it at a slope the
//! country decides -- a fifth on the plain, steeper than one in the
//! mountains, which is a gorge. The ground is the lower of what it was and
//! the valley (`soft_min`), so a valley is only ever *cut*, and **the
//! ridges between two valleys are simply what neither cut**: nothing is
//! drawn there, they are left.
//!
//! The floor falls with the broad country the link falls by. Where the
//! country lets a river be wet (`fade`) it is the floodplain a little over
//! the sea; above, the valley runs on dry, its floor a few blocks under the
//! broad country, so a valley goes up to its spring however high that is.
//! Downstream the broad country only falls and the wet share only grows, so
//! **the floor never rises downstream** (`a_valley_floor_never_rises_downstream`).
//!
//! ## Rejected
//!
//! * **An erosion simulation.** Thermal and hydraulic erosion over a height
//!   field is the real answer and a question about a whole basin at once; a
//!   chunk here is made from its own columns (`generate_chunk`). A valley
//!   as a function of a column's distance to the links it already finds for
//!   its banks costs a few multiplications a link.
//! * **The old valley, a blend toward the floodplain over a fixed width.**
//!   Three hundred blocks for a river whatever the country: a gentle
//!   hollow in the mountains, where a river is in a gorge, and the river on
//!   a slope when the fade let only part of it through -- a channel cut
//!   halfway down a hillside with nothing either side.
//! * **A Catmull-Rom spline through the nodes.** It passes *through* every
//!   node, and the curve of a tributary through its confluence node then
//!   leaves it in its own direction -- the right angle again. Cutting the
//!   corners puts the confluence where the curves meet, on the river's next
//!   link, tangent to it.

use super::{smoothstep, WorldGen, SEA_LEVEL};

/// How many straight steps a curved piece is measured along. Eight is under
/// a block from the true curve for the widest bend of the 512-block lattice
/// (a quarter of a link deep, a hundred and twenty-eight blocks), and the
/// curve is a bank's noise wide anyway.
const SEGMENTS: usize = 8;

/// One stretch of a channel's line: a quadratic curve from `a` to `b`
/// pulled toward `c`, or a straight one (`c` at the middle).
#[derive(Clone, Copy, Debug)]
pub(super) struct Piece {
    pub a: (f64, f64),
    pub c: (f64, f64),
    pub b: (f64, f64),
}

/// The nearest point of a piece to a column.
#[derive(Clone, Copy, Debug)]
pub(super) struct Near {
    pub distance: f64,
    /// How far along the piece, 0 .. 1.
    pub s: f64,
    /// The way the line runs there, unit length.
    pub along: (f64, f64),
    /// The point itself.
    pub point: (f64, f64),
}

pub(super) fn mid(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

impl Piece {
    pub(super) fn straight(a: (f64, f64), b: (f64, f64)) -> Piece {
        Piece { a, c: mid(a, b), b }
    }

    pub(super) fn round(a: (f64, f64), c: (f64, f64), b: (f64, f64)) -> Piece {
        Piece { a, c, b }
    }

    pub(super) fn at(&self, s: f64) -> (f64, f64) {
        let (u, v) = ((1.0 - s) * (1.0 - s), 2.0 * s * (1.0 - s));
        let w = s * s;
        (
            u * self.a.0 + v * self.c.0 + w * self.b.0,
            u * self.a.1 + v * self.c.1 + w * self.b.1,
        )
    }

    /// How much further than this from `c` no point of the piece lies: the
    /// curve is inside the triangle of its three points. What lets a column
    /// pass over a piece without measuring it.
    pub(super) fn radius(&self) -> f64 {
        (self.a.0 - self.c.0)
            .hypot(self.a.1 - self.c.1)
            .max((self.b.0 - self.c.0).hypot(self.b.1 - self.c.1))
    }

    /// The nearest point of the piece to `p`, over `SEGMENTS` straight steps.
    pub(super) fn nearest(&self, p: (f64, f64)) -> Near {
        let mut best = Near { distance: f64::INFINITY, s: 0.0, along: (1.0, 0.0), point: self.a };
        let mut from = self.a;
        for step in 1..=SEGMENTS {
            let s1 = step as f64 / SEGMENTS as f64;
            let to = self.at(s1);
            let (ex, ez) = (to.0 - from.0, to.1 - from.1);
            let length2 = ex * ex + ez * ez;
            if length2 > 1e-12 {
                let t = (((p.0 - from.0) * ex + (p.1 - from.1) * ez) / length2).clamp(0.0, 1.0);
                let q = (from.0 + ex * t, from.1 + ez * t);
                let distance = (p.0 - q.0).hypot(p.1 - q.1);
                if distance < best.distance {
                    let length = length2.sqrt();
                    best = Near {
                        distance,
                        s: (f64::from(step as u32 - 1) + t) / SEGMENTS as f64,
                        along: (ex / length, ez / length),
                        point: q,
                    };
                }
            }
            from = to;
        }
        best
    }

    /// The piece's length, over the same steps.
    pub(super) fn length(&self) -> f64 {
        let mut from = self.a;
        let mut total = 0.0;
        for step in 1..=SEGMENTS {
            let to = self.at(step as f64 / SEGMENTS as f64);
            total += (to.0 - from.0).hypot(to.1 - from.1);
            from = to;
        }
        total
    }
}

/// The broad country's rise over the sea at which a valley is a lowland's,
/// and at which it is an upland's: between the two it is between.
const UPLAND: (f64, f64) = (14.0, 70.0);

/// How far each side of the line the floor of a valley runs flat, in the
/// channel's half widths: **five on a lowland**, a floodplain five channels
/// wide that a river wanders over, and **a quarter more than the channel in
/// an upland**, where the water has the whole floor.
const PLAIN: (f64, f64) = (5.0, 1.25);

/// How steeply a valley's walls rise from its floor, a lowland's and an
/// upland's. **A fifth and over one**: a lowland's valley side is a slope
/// you walk up without noticing and a mountain river is in a gorge whose
/// walls want a hand. Measured against the bench and scree rules, which
/// read slopes past one as faces.
const WALL: (f64, f64) = (0.22, 1.1);

/// How deep a dry valley lies under the broad country it runs through, from
/// a brook's to a river's: what makes a valley one before any water is in
/// it.
const INCISION: (f64, f64) = (2.0, 8.0);

/// How soft the valley's rim is, in blocks: the soft minimum's width, so
/// the wall meets the country above it with a shoulder and not a crease.
const RIM: f64 = 4.0;

/// How far a dry stream bed lies under its valley's floor.
pub(super) const DRY_BED: f64 = 1.5;

/// A valley at one place along its line: its floor, how wide the floor
/// runs each side, and how steep its walls are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Valley {
    pub floor: f64,
    pub plain: f64,
    pub wall: f64,
}

impl Valley {
    /// The valley where the channel is `half_width` each side, the broad
    /// country along its line stands at `ground`, `share` of the way from a
    /// brook to a river, and `wet` of the way into water the country lets it
    /// be (`Reach::fade`).
    pub(super) fn of(half_width: f64, share: f64, ground: f64, wet: f64) -> Valley {
        let rise = (ground - f64::from(SEA_LEVEL)).max(0.0);
        let upland = smoothstep(UPLAND.0, UPLAND.1, rise);
        let incision = INCISION.0 + (INCISION.1 - INCISION.0) * share.clamp(0.0, 1.0);
        let dry = (ground - incision).max(WorldGen::FLOODPLAIN);
        let wet = wet.clamp(0.0, 1.0);
        Valley {
            floor: dry + (WorldGen::FLOODPLAIN - dry) * wet,
            plain: half_width * (PLAIN.0 + (PLAIN.1 - PLAIN.0) * upland),
            wall: WALL.0 + (WALL.1 - WALL.0) * upland,
        }
    }

    /// The valley's height `distance` from its line: the floor, then the
    /// wall, with a rounded foot.
    pub(super) fn height_at(&self, distance: f64) -> f64 {
        let past = distance - self.plain;
        let knee = (0.25 * self.plain).max(2.0);
        let rise = if past <= -knee {
            0.0
        } else if past >= knee {
            past
        } else {
            (past + knee) * (past + knee) / (4.0 * knee)
        };
        self.floor + rise * self.wall
    }

    /// The width of the flat floor, both sides, in blocks: what the tests
    /// hold a lowland's and an upland's against.
    #[cfg(test)]
    pub(super) fn floor_width(&self) -> f64 {
        2.0 * self.plain
    }
}

/// A valley's height lifted out of the way as `distance` nears `reach`, the
/// furthest a column looks for a line: a column just inside it and one just
/// outside cut the same, which is nothing.
pub(super) fn reached(height: f64, distance: f64, reach: f64) -> f64 {
    height + 400.0 * smoothstep(0.7 * reach, reach, distance)
}

/// The lower of two heights, with a rounded join `RIM` wide.
pub(super) fn soft_min(a: f64, b: f64) -> f64 {
    let gap = (a - b).abs();
    if gap >= RIM {
        a.min(b)
    } else {
        a.min(b) - (RIM - gap) * (RIM - gap) / (4.0 * RIM)
    }
}

#[cfg(test)]
#[path = "valleys_tests.rs"]
mod tests;
