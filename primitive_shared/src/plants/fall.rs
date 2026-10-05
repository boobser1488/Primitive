//! **A felled tree coming down**: the picture of the fall, which the server
//! and every client work out from the same cells.
//!
//! ## What was asked
//!
//! "при падении дерева сделай анимацию, как оно падает, а затем нормально
//! создай упавшее дерево с учётом плавных переходов; момент падения и
//! создания дерева должен быть без стыка." A tree used to vanish from its
//! stump and appear on the ground in the same tick -- the trunk lying along
//! the lane before the axe had finished its swing.
//!
//! And then, said again: "хочу, чтобы создавался физический объект --
//! дерево с ветками, копия того, что стояло, -- оно должно падать."
//!
//! ## How it goes
//!
//! **The tree is one rigid thing.** Its own cells -- trunk, limbs, boughs,
//! crown, fruit -- are lifted out of the world together, and the picture of
//! them turns over about the foot of the trunk on the side it falls to,
//! slowly at first and faster as it goes, as a pole tips; it drops onto
//! whatever it meets, and kicks back up once as it lands ([`tipped`]). Every
//! piece moves by the one transform ([`TreeFall::pose_of`]), so the tree in
//! the air is the tree that stood, turned.
//!
//! **Its last pose is on the grid**, which is what lets it end as blocks: a
//! quarter turn about the edge of the stump's cell maps every cell onto a
//! cell ([`TreeFall::landed_of`], whole numbers both ways), and the drop onto
//! the ground is whole cells (`drop`). The server finds that drop by
//! lowering the turned tree until its wood rests on something, or lifting it
//! a cell over a lip or a low wall in its way (`felling::topple`), writes the
//! logs where it came to rest, and is the only one that decides it; a client
//! draws the turn from the same numbers and cannot disagree.
//!
//! **A rigid trunk lies on its highest support**, over a step or down a
//! slope, as a log on a hillside does: it does not bend to follow the
//! ground. A lip under a log is packed whole (`types::packs_a_lip`), so no
//! log lies a quarter over turf. Rejected: *a trunk laid cell by cell along
//! the ground* (the first answer to this request), which came apart into a
//! stair of logs in mid-air -- not the tree that stood, which is the whole of
//! what was asked.
//!
//! ## Why there is no seam
//!
//! **A log is drawn falling as the block it will be when it lands**, in the
//! cell it will land in, turned back by what is left of the fall
//! ([`TreeFall::laid_pose`]). At the end of the fall what is left is nothing:
//! the turn is the identity and the centre is the cell's, so the last frame
//! is the very geometry the mesher draws for that log -- not a picture
//! fitted to it, the same numbers.
//!
//! Rejected: **laying the logs at once and hiding them on the client until
//! the picture is done.** The server's world would hold a trunk the player
//! cannot see, and walk into for a second and a half; and a client that
//! never heard of the fall would draw it lying from the first tick.
//!
//! **What is not a log breaks off as it lands** -- the leaves, the twigs, the
//! fruit, a hive, a log with nowhere to lie -- shrinking away over the last
//! part of the tip ([`TreeFall::falling_pose`]) and coming down as sticks,
//! fruit, honey and timber at the stump (`lib::fell_tree`). Rejected: *lying
//! leaf blocks*: a crown turned on its side is a wall of leaves four high
//! hanging over a slope, a hedge to chop through after every felling, and
//! leaves in the world are a living crown's, which grows and drops fruit.

use serde::{Deserialize, Serialize};

use crate::types::BlockId;

/// A cell of the world.
pub type Cell = (i32, i32, i32);

/// How long the trunk takes to tip from upright to the ground.
///
/// About what a ten-metre pole takes, and short enough that a player who
/// swung the axe is not left watching: a falling rod of length L reaches the
/// ground in roughly 1.2 √(L / g) after a nudge, and a slow start is most of
/// it.
pub const TIP_SECONDS: f32 = 1.2;
/// ...and how long the bounce takes, after.
pub const BOUNCE_SECONDS: f32 = 0.3;
/// The whole of the fall: when the server writes the logs, and when the
/// client's picture of them stops moving.
pub const FALL_SECONDS: f32 = TIP_SECONDS + BOUNCE_SECONDS;
/// How far the trunk kicks back up at the bounce, in radians: a few degrees,
/// which over a ten-log trunk lifts the crown end a third of a block.
const BOUNCE: f64 = 0.06;

/// The share of the tip after which what is not a log starts to go: the
/// crown is in the ground by the end of it, and shrinking it away over the
/// last part of the fall is what keeps it out of the turf.
const CROWN_GOES: f64 = 0.7;

/// How many server ticks the fall takes at `tick_rate_hz`, rounded up: the
/// server lands the logs no earlier than the client's picture has them down.
pub fn landing_ticks(tick_rate_hz: f32) -> u64 {
    (f64::from(FALL_SECONDS) * f64::from(tick_rate_hz.max(1.0))).ceil() as u64
}

/// A tree coming down: what the server tells every client in sight of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeFall {
    /// The cell that was cut.
    pub stump: Cell,
    /// Which way it goes, as one step along x or z.
    pub toward: (i8, i8),
    /// How many whole cells the turned tree drops onto the ground (negative)
    /// or is lifted over what is in its way (positive) by the time it rests.
    pub drop: i8,
    /// Each log as it will lie, already oriented: what the server writes
    /// when the fall is over, cell for cell.
    pub laid: Vec<(Cell, BlockId)>,
    /// Everything else that came down with it, where it stood: drawn falling
    /// and gone by the time it lands.
    pub falling: Vec<(Cell, BlockId)>,
}

/// Where one piece is drawn at one moment. A point `q` of the drawn block,
/// measured from the middle of the cell it is drawn for, is at
/// `centre + scale * rotation * q` in the world ([`Pose::place`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub centre: [f64; 3],
    /// Rows of a rotation matrix.
    pub rotation: [[f64; 3]; 3],
    pub scale: f64,
}

impl Pose {
    /// Where the point `q` of the drawn block is, `q` from its cell's middle.
    pub fn place(&self, q: [f64; 3]) -> [f64; 3] {
        let r = &self.rotation;
        let mut out = self.centre;
        for (row, o) in r.iter().zip(out.iter_mut()) {
            *o += self.scale * (row[0] * q[0] + row[1] * q[1] + row[2] * q[2]);
        }
        out
    }
}

/// How far over the trunk is, in radians, `seconds` after the cut: nought
/// standing, a quarter turn on the ground.
///
/// **Faster as it goes**, as a pole tips -- the angle grows as the square of
/// the time, which is a steady angular acceleration and reads as a weight
/// coming down rather than a door swinging shut. Then **one bounce**, a few
/// degrees back up and down again, and exactly a quarter turn from then on.
pub fn tipped(seconds: f32) -> f64 {
    let quarter = std::f64::consts::FRAC_PI_2;
    // Exactly down from the moment the fall is over, whatever the sum of the
    // two phases rounds to: the last frame is a quarter turn to the bit.
    if is_over(seconds) {
        return quarter;
    }
    let t = f64::from(seconds.max(0.0));
    let tip = f64::from(TIP_SECONDS);
    if t < tip {
        let u = t / tip;
        return quarter * u * u;
    }
    let v = (t - tip) / f64::from(BOUNCE_SECONDS);
    if v >= 1.0 {
        return quarter;
    }
    quarter - BOUNCE * (std::f64::consts::PI * v).sin()
}

/// How much of its drop (`TreeFall::drop`) the tree has come, `seconds`
/// after the cut: a smooth step over the tip, and all of it from the moment
/// it first meets the ground.
fn settled(seconds: f32) -> f64 {
    let u = (f64::from(seconds) / f64::from(TIP_SECONDS)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Is the fall over at `seconds` -- every log where it is laid?
pub fn is_over(seconds: f32) -> bool {
    seconds >= FALL_SECONDS
}

fn middle((x, y, z): Cell) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5]
}

/// The rotation by `angle` about the unit `axis` (Rodrigues).
fn turn(axis: [f64; 3], angle: f64) -> [[f64; 3]; 3] {
    let (s, c) = angle.sin_cos();
    let [x, y, z] = axis;
    let k = 1.0 - c;
    [
        [c + x * x * k, x * y * k - z * s, x * z * k + y * s],
        [y * x * k + z * s, c + y * y * k, y * z * k - x * s],
        [z * x * k - y * s, z * y * k + x * s, c + z * z * k],
    ]
}

fn apply(r: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        r[0][0] * v[0] + r[0][1] * v[1] + r[0][2] * v[2],
        r[1][0] * v[0] + r[1][1] * v[1] + r[1][2] * v[2],
        r[2][0] * v[0] + r[2][1] * v[1] + r[2][2] * v[2],
    ]
}

impl TreeFall {
    fn step(&self) -> (f64, f64) {
        (f64::from(self.toward.0), f64::from(self.toward.1))
    }

    /// The edge of the trunk's foot on the side it falls to: what it turns
    /// over, the way a pole goes over the lip of its stump.
    fn pivot(&self) -> [f64; 3] {
        let (dx, dz) = self.step();
        let (x, y, z) = self.stump;
        [f64::from(x) + 0.5 + dx * 0.5, f64::from(y) + 1.0, f64::from(z) + 0.5 + dz * 0.5]
    }

    /// The axis it turns about: across the fall, so that "up" turns into
    /// "toward".
    fn axis(&self) -> [f64; 3] {
        let (dx, dz) = self.step();
        [dz, 0.0, -dx]
    }

    /// Where a cell is along the fall from the stump's column, how far up
    /// from the cut's top, and where across.
    fn frame(&self, (x, y, z): Cell) -> (i32, i32, i32) {
        let (sx, sy, sz) = self.stump;
        let (dx, dz) = (i32::from(self.toward.0), i32::from(self.toward.1));
        if dx != 0 {
            ((x - sx) * dx, y - (sy + 1), z)
        } else {
            ((z - sz) * dz, y - (sy + 1), x)
        }
    }

    fn unframe(&self, (along, up, across): (i32, i32, i32)) -> Cell {
        let (sx, sy, sz) = self.stump;
        let (dx, dz) = (i32::from(self.toward.0), i32::from(self.toward.1));
        let y = sy + 1 + up;
        if dx != 0 {
            (sx + along * dx, y, across)
        } else {
            (across, y, sz + along * dz)
        }
    }

    /// **Where the piece that stood at `from` lies when the tree is down**:
    /// turned a quarter about the edge of the stump's cell, and dropped. In
    /// whole numbers -- the middle of a cell is half a cell from the pivot's
    /// edge either way, and a quarter turn swaps the two -- so it is exactly
    /// a cell, which is what the server writes.
    pub fn landed_of(&self, from: Cell) -> Cell {
        let (along, up, across) = self.frame(from);
        self.unframe((up + 1, -along + i32::from(self.drop), across))
    }

    /// ...and the other way: where the piece that lies at `to` stood.
    pub fn stood_at(&self, to: Cell) -> Cell {
        let (along, up, across) = self.frame(to);
        self.unframe((i32::from(self.drop) - up, along - 1, across))
    }

    /// The cells the laid logs stood in, which are drawn by those logs
    /// rather than by themselves: what `falling` leaves out.
    pub fn stood_cells(&self) -> impl Iterator<Item = Cell> + '_ {
        self.laid.iter().map(|&(cell, _)| self.stood_at(cell))
    }

    /// **The one transform of the whole tree** at `seconds`: a point that
    /// stood at `p` is turned by the tip about the pivot and carried by as
    /// much of the drop as it has come.
    pub fn pose_of(&self, p: [f64; 3], seconds: f32) -> [f64; 3] {
        let pivot = self.pivot();
        let r = turn(self.axis(), tipped(seconds));
        let rel = [p[0] - pivot[0], p[1] - pivot[1], p[2] - pivot[2]];
        let turned = apply(&r, rel);
        let down = f64::from(self.drop) * settled(seconds);
        [pivot[0] + turned[0], pivot[1] + turned[1] + down, pivot[2] + turned[2]]
    }

    /// **Where the log that will lie at `to` is drawn, `seconds` after the
    /// cut**, as the block it will be (oriented, laid) drawn for the cell
    /// `to`: the tree's one transform of where it stood, the laid block
    /// turned back by what is left of the tip. Upright in the standing tree
    /// at the start; at [`FALL_SECONDS`] and after, the identity at `to` --
    /// exactly the block the server lays.
    pub fn laid_pose(&self, to: Cell, seconds: f32) -> Pose {
        if is_over(seconds) {
            return Pose { centre: middle(to), rotation: IDENTITY, scale: 1.0 };
        }
        let quarter = std::f64::consts::FRAC_PI_2;
        let centre = self.pose_of(middle(self.stood_at(to)), seconds);
        Pose { centre, rotation: turn(self.axis(), tipped(seconds) - quarter), scale: 1.0 }
    }

    /// Where something that falls with the tree and does not lie -- a leaf,
    /// a twig, fruit, a hive, a log with nowhere to go -- is drawn, as the
    /// block it was in the cell it stood in: the tree's one transform, and
    /// gone by the time the tree is down. The last part of the tip shrinks it
    /// to nothing about its own middle -- it breaks off as it hits -- so a
    /// crown does not sink through the turf it lands on.
    pub fn falling_pose(&self, from: Cell, seconds: f32) -> Pose {
        let seconds = seconds.min(TIP_SECONDS);
        let u = f64::from(seconds / TIP_SECONDS).clamp(0.0, 1.0);
        let scale = ((1.0 - u) / (1.0 - CROWN_GOES)).clamp(0.0, 1.0);
        Pose { centre: self.pose_of(middle(from), seconds), rotation: turn(self.axis(), tipped(seconds)), scale }
    }

    /// Every cell named, moved by `f` -- for the wrap of a planet's x.
    pub fn move_cells(&mut self, mut f: impl FnMut(&mut i32)) {
        f(&mut self.stump.0);
        for (cell, _) in self.laid.iter_mut().chain(self.falling.iter_mut()) {
            f(&mut cell.0);
        }
    }
}

/// No turn at all.
pub const IDENTITY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

#[cfg(test)]
#[path = "fall_tests.rs"]
mod tests;
