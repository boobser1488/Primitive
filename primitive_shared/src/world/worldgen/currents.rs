//! Which way a river's water is going, and how fast.
//!
//! ## What was asked
//!
//! "Сделай быстрые реки с течением": a river that carries what is in it,
//! lazy on the flat and a rapid where the country falls, so that crossing one
//! is a choice of where -- a calm reach, a ford -- and not a swim straight
//! over wherever the path met the bank.
//!
//! ## Where the current comes from
//!
//! **Chosen: the fall of the country along the channel.** Every river here
//! holds its water at the sea's level (`scale::EARTH_RIVERS`), so the water's
//! own surface is flat from its mouth to where it peters out in the hills and
//! says nothing about which way is down. The country it was cut through does:
//! the ground before the rivers (`WorldGen::land_before_rivers`) is read a
//! little way up and down the channel, and the water runs toward the lower
//! end, as fast as that ground falls. A river through a plain is a slow
//! slide, and where it leaves the hills through a steep valley it is a rapid.
//!
//! The direction is the channel's own -- square to the river field's slope,
//! which is what the channel is cut along -- multiplied by the fall along it,
//! so it has no sign to choose: turned the other way along the channel, the
//! fall changes sign with it and the product does not. That is also what
//! keeps it continuous. Where the country along a river rises and falls
//! again the water runs down both sides into the low place and stands there:
//! a pool between two reaches, with slack water in it, which a real river has
//! wherever its bed levels out.
//!
//! **Strongest in the middle of the channel and slack at the bank**, in
//! proportion to how deep into the channel a column is. A swimmer who keeps
//! to the edge of a rapid can work along it; one who strikes out across the
//! middle is taken.
//!
//! **Worked out from the generator on both sides of the wire**, as the sea's
//! circulation is from the clock (`fluid::current_at`): the client predicting
//! a swimmer or a raft and the server moving a raft or a dropped stick ask
//! the same seed the same question, and nothing is sent.
//!
//! Rejected:
//! * *The fluid simulation's own flow.* A raft already feels water running
//!   from a fuller cell into an emptier one (`raft::current`), but a river
//!   here is a channel of full cells at one level -- there is no difference
//!   to feel, and making one would be making the water drain.
//! * *Water that actually falls: a river stepped down its valley.* Water is
//!   conserved (`fluid`), and a reach standing a block over the next runs
//!   into it on the first tick until the upper one is dry. Holding it would
//!   need a weir of stone at every step, which is a different generator and
//!   a river nobody could row down.
//! * *A direction per river*, toward its mouth. A river here is a contour of
//!   a noise field and has no source and no mouth to point at; and a whole
//!   river flowing one way is a river that pours uphill somewhere along it.
//!
//! **What it does not know about is a player's own work.** The current is
//! the river's as it was generated: dam a river and the water above the dam
//! still pulls, dig a new channel and the water in it does not. The callers
//! only ask it about a body that is actually in water at the river's level,
//! so a dry bed carries nothing, and a canal is still water.

use super::scale::RiverOrder;
use super::{smoothstep, Preset, WorldGen, SEA_LEVEL};

/// How deep into its channel a column has to be before the water there
/// moves at all, and where it moves at full speed: `channel` is 1 on the
/// river's middle line and 0 where the cut meets the untouched bank, and the
/// water's edge is a little inside two thirds of the way in.
const SLACK_BANK: f64 = 0.35;
const FULL_STREAM: f64 = 0.85;

/// How steeply the country has to fall along a river for its water to run at
/// half its calm speed: very little. Almost every reach is running, and only
/// where the ground is level to a block in a few hundred does it stand.
const HALF_CALM_FALL: f64 = 0.004;

/// Where a reach starts to be a rapid, and where it is all rapid, as the fall
/// of the country along the channel: nine blocks in a hundred, and twenty.
///
/// **Measured against where the rivers are** (`how_fast_the_rivers_run`, two
/// seeds). A real river breaks white at a gradient of a few per cent, and
/// three and eight were tried first: three crossings in ten of a river were
/// rapids, and a brook's every tenth. The country a river runs through here
/// is hillier than the gradient of its own bed would be -- the fall is read
/// off the land it was cut through, hills and all -- so the line is higher
/// than a hydrologist's. At nine and twenty a river is a rapid at about one
/// crossing in four, where it comes down out of hills, a brook at one in
/// ten, and a great river never: the rest is lazy water a player swims.
const RAPID_FROM: f64 = 0.09;
const RAPID_TO: f64 = 0.2;

/// The speed a current has to reach before the water is drawn as broken
/// white water and a swimmer is not expected to hold against it, in blocks a
/// second: a little under what a swimmer makes (`physics::WATER_MOVE_FACTOR`
/// on a walking pace, about 1.6).
pub const RAPID_SPEED: f32 = 1.5;

/// How fast one order of river's water runs: calm, the speed of a reach the
/// country barely falls along; `rapid`, what a steep reach adds to it; and
/// `reach`, how far up and down the channel the country's fall is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Flow {
    pub calm: f32,
    pub rapid: f32,
    pub reach: f64,
}

impl WorldGen {
    /// **Which way the river under this point is running**, in blocks a
    /// second as (x, z), and nothing at all anywhere that is not a
    /// generated river's channel at the river's level.
    ///
    /// `y` is where the body asking is: water above the sea's level is a
    /// lake or a pond, which stands still whatever channel it lies over.
    ///
    /// Continuous in `x` and `z` -- the four columns round the point are
    /// read and blended -- so a body crossing from one column to the next is
    /// not jolted, and a raft astride a line of columns is not torn.
    pub fn river_current(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        if self.preset == Preset::Test || !x.is_finite() || !z.is_finite() || !y.is_finite() {
            return (0.0, 0.0);
        }
        if y > SEA_LEVEL as f32 + 0.5 {
            return (0.0, 0.0);
        }
        // Column centres are at half blocks.
        let (u, v) = (f64::from(x) - 0.5, f64::from(z) - 0.5);
        let (i, k) = (u.floor(), v.floor());
        let (fu, fv) = ((u - i) as f32, (v - k) as f32);
        let (i, k) = (i as i32, k as i32);
        let at = |dx: i32, dz: i32| {
            let (px, pz) = self.on_planet(i.wrapping_add(dx), k.wrapping_add(dz));
            self.column_current(px, pz)
        };
        let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
        let blend = |a: f32, b: f32, c: f32, d: f32| {
            let near = a + (b - a) * fu;
            let far = c + (d - c) * fu;
            near + (far - near) * fv
        };
        (blend(a.0, b.0, c.0, d.0), blend(a.1, b.1, c.1, d.1))
    }

    /// The current at one column of the planet. See `river_current`.
    ///
    /// Walks the orders exactly as `terrain_height` cuts them, widest first
    /// and each on the ground the wider ones left, so a channel carries water
    /// exactly where it was cut.
    pub(super) fn column_current(&self, gx: i32, gz: i32) -> (f32, f32) {
        let (land, island) = self.land_before_rivers(gx, gz);
        if island {
            return (0.0, 0.0);
        }
        let mut height = land;
        let mut flow = (0.0f32, 0.0f32);
        for order in self.river_orders() {
            let (order, cut) = self.river_and_order(order, gx, gz, height);
            if cut.channel > SLACK_BANK {
                let (dx, dz) = self.order_current(&order, gx, gz, smoothstep(SLACK_BANK, FULL_STREAM, cut.channel));
                flow.0 += dx;
                flow.1 += dz;
            }
            height = self.cut_order(&order, gx, gz, height, &cut);
        }
        flow
    }

    /// One order's current at a column `share` of the way into full stream.
    fn order_current(&self, order: &RiverOrder, gx: i32, gz: i32, share: f64) -> (f32, f32) {
        // **A network knows which way it runs**: down its link, at the speed
        // the broad country falls along it. No field to take a slope of, and
        // no question of which way along the line is down.
        if let Some(network) = order.catchment {
            let Some(reach) = self.network_reach(network, gx, gz) else {
                return (0.0, 0.0);
            };
            let fall = reach.fall;
            let speed = f64::from(order.flow.calm) * fall / (fall + HALF_CALM_FALL)
                + f64::from(order.flow.rapid) * smoothstep(RAPID_FROM, RAPID_TO, fall);
            return ((reach.along.0 * speed * share) as f32, (reach.along.1 * speed * share) as f32);
        }
        let (x, z) = (f64::from(gx), f64::from(gz));
        // Along the channel: square to the field's slope, which points
        // across it. A central difference two blocks wide, finer than the
        // cut's own, because this is a direction a player swims against and
        // not a distance to a bank.
        const ACROSS: f64 = 2.0;
        let sx = self.river_field(order, x + ACROSS, z) - self.river_field(order, x - ACROSS, z);
        let sz = self.river_field(order, x, z + ACROSS) - self.river_field(order, x, z - ACROSS);
        let length = sx.hypot(sz);
        if length <= f64::EPSILON {
            return (0.0, 0.0);
        }
        let (tx, tz) = (-sz / length, sx / length);
        // How the country falls along it, over the order's reach either way.
        let reach = order.flow.reach;
        let ahead = self.land_before_rivers((x + tx * reach).round() as i32, (z + tz * reach).round() as i32).0;
        let behind = self.land_before_rivers((x - tx * reach).round() as i32, (z - tz * reach).round() as i32).0;
        let rise = (ahead - behind) / (2.0 * reach);
        let fall = rise.abs();
        let speed = f64::from(order.flow.calm) * fall / (fall + HALF_CALM_FALL)
            + f64::from(order.flow.rapid) * smoothstep(RAPID_FROM, RAPID_TO, fall);
        // Down the country: against the rise.
        let along = -rise.signum() * speed * share;
        ((tx * along) as f32, (tz * along) as f32)
    }
}

#[cfg(test)]
#[path = "currents_tests.rs"]
mod tests;
