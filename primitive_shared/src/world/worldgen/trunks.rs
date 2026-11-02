//! The great rivers of a planet in the `Catchments` edition: a continent's
//! drainage, counted to its last node on a lattice laid over the whole
//! planet, and drawn where a basin has grown big enough to carry one. The
//! brooks and rivers of `catchments` fall into them or into the sea.
//!
//! ## What was asked
//!
//! "Нормально что реки на других островах продолжаются там же где и
//! заканчиваются на прошлом?" The first cut of this edition kept the great
//! river of the landforms: the zero lines of a wave laid east and west across
//! the whole planet (`landforms::drained_field`). A wave knows nothing of
//! land, so its line ran out to sea at one coast and came ashore on the next
//! island exactly where it had left the last -- and the networks, which
//! could count only forty nodes of country (`catchments::REACH`, five
//! kilometres), had no way of growing anything bigger themselves.
//!
//! ## What is drawn
//!
//! **One lattice over the whole planet**, `spacing` blocks a node: never
//! finer than four of the networks' nodes (`SPACING_LEAST`), and never more
//! than `COLUMNS_MOST` round the lap, so the whole of it is a few tens of
//! thousands of nodes on every size of planet and is built once a world --
//! in a second or two on a few cores -- and kept. Each node has the broad
//! country under it (`broad_ground`, the same terms the networks fall by,
//! with no river cut in yet), jittered in its cell like the networks' nodes
//! so the lattice never shows.
//!
//! * **Every pit is filled** (a priority flood from the sea): a hollow of
//!   the broad country is brimmed to its lowest rim, a step higher at every
//!   node away from the rim, so the water that gathers in it runs on over
//!   that rim toward the sea. Every node of land drains, link by link, to the
//!   sea of its own landmass -- the flood starts in the sea and can only
//!   reach a node across land -- and a great river is never laid across a
//!   strait, because a node of sea is where every link ends.
//! * **A link between two nodes of land that crosses water is no link**
//!   (`SHORE`): a strait or a bay narrower than the lattice has land at both
//!   its ends, and the flood does not cross it, nor does any river.
//! * **Each node drains to the neighbour of its eight it falls to most
//!   steeply** on the filled country, as the networks' nodes do.
//! * **How much country drains through a node is counted whole**: a basin
//!   is a few thousand of these nodes at the most, and the lattice is the
//!   whole planet, so there is no cap and no margin to need one.
//! * **A great river is drawn down every link whose country is past
//!   `START_KM2`**, as wide as a river of the networks at that count and
//!   widening to the great river of the Earth's orders by `FULL_KM2` -- on
//!   the logarithm of the area, which is how a river's width goes with what
//!   it drains (a tenfold basin is a river about three times as wide). It
//!   fades in and out with the filled country along its link, which only
//!   falls downstream: once a great river is there it stays to the sea.
//!
//! So a great river is where the country is big enough to make one, and it
//! ends where its own land does.
//!
//! ## How the networks nest into it
//!
//! `drainage_ground` -- the country the networks fall by -- has these
//! rivers cut into it, and a node of the networks beside one is an outlet
//! whose links end on its line (`catchments::Node::mouth`). So every brook
//! within forty links of a great river runs into it, the river it falls into
//! is the one the continent's drainage made, and a river of the networks at
//! its full width (forty of their nodes) meets great rivers that start at
//! a little over twice that country: the widths run on from a brook at a
//! spring to a great river at a delta without a step in them.
//!
//! ## Rejected
//!
//! * **Lifting the networks' cap.** The cap is what lets a region of the
//!   networks be known from its own window (`catchments`, "Why a count
//!   capped at REACH"); a basin uncapped is a continent wide, and a continent
//!   at a hundred and twenty-eight blocks a node is millions of nodes. The
//!   width of a great river is a question about the whole basin, and a
//!   coarse lattice that sees the whole basin answers it at the price of a
//!   few tens of thousands.
//! * **A lattice in fixed blocks, in regions with a margin**, as the networks
//!   are. Its margin would have to be a basin wide again; and a planet's
//!   continents are drawn in fractions of its lap (`plates`), so a lattice in
//!   fractions of the lap sees the same continents on every size of planet.
//!   What it costs is the middle of the scale on the Earth-sized planet,
//!   whose great-river lattice is a hundred and fifty kilometres a node: its
//!   great rivers are the Amazons, and a basin of a few hundred square
//!   kilometres there has only the networks' five kilometres of river.
//! * **Lakes in the filled pits.** TFC keeps them; here a filled hollow is
//!   country the river runs through, and the proved basins of `lake_site`
//!   are the lakes. A filled pit of the broad country is kilometres across
//!   and a few blocks deep, which is a marsh at the most, not a lake anybody
//!   would see as one.
//! * **Every link drawn**, a great river from every node. The lattice is
//!   four of the networks' nodes a link on the smallest planet and the
//!   networks already draw the first five kilometres; drawn from the first
//!   node, the great rivers would be the networks' rivers a second time.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::{Arc, Mutex, OnceLock};

use super::catchments::{in_parallel, note_wait, Reach, AROUND, JITTER, RIVER};
use super::scale::{Network, RiverOrder, EARTH_RIVERS};
use super::{hash2, smoothstep, WorldGen, WorldKey, SEA_LEVEL};

/// The finest the great rivers' lattice is laid, in blocks: four of the
/// networks' nodes, so a great river's link is never a link of theirs. And
/// how many nodes it has round the lap at the most: the smallest planet is
/// laid at the finest (128 round), every larger one at this many.
const SPACING_LEAST: i32 = 4 * super::catchments::NODE;
const COLUMNS_MOST: i32 = 256;

/// How much country -- square kilometres -- a great river starts at, and at
/// how much it is the widest the Earth's orders have. **One and a half, and
/// twenty-four**: the networks' rivers are at their full width at two thirds
/// of a square kilometre (`catchments::REACH`), so a great river starts at a
/// little over twice that, as wide as one of them; and the largest basin of
/// a small planet's continents is thirty-odd square kilometres (thirty-six
/// on seed 1337), so its widest rivers are at their widest over their last
/// few links. At forty, measured, not one link on that planet reached it:
/// every great river was two thirds of one. On a larger planet the lattice is
/// coarser, and both are at least `START_NODES` and `FULL_NODES` of its own
/// nodes, so a great river is never one link of a lattice too coarse to know
/// where it goes.
pub(super) const START_KM2: f64 = 1.5;
pub(super) const FULL_KM2: f64 = 24.0;

const START_NODES: u32 = 3;
const FULL_NODES: u32 = 60;

/// A node at or under this height over the sea's level is the sea.
const OUTLET: f64 = 0.5;

/// How high over the sea's level the ground along a link between two nodes
/// of land has to stand everywhere for the link to be dry, and at how many
/// points at the most it is read.
///
/// **Read at the slow fields' own lattice points** (`scale::SLOW_STEP`), a
/// step of it apart: a chunk reads the slow fields blended between those
/// points, and a link read between them at their exact values was "on land"
/// where a chunk drew open water -- seven blocks under the sea at a strait
/// the tests found, the coast between two lattice points being where the
/// blend and the field part most. At a lattice point the blend is the field.
/// Twelve points: a link of the smallest planet is eight to twelve steps.
const SHORE: f64 = 1.0;

/// Only a link with a node this low over the sea is read for water at all:
/// sea between two nodes both twenty blocks up is a fjord a link long, and
/// there are none in the broad country. Reading every pair of land nodes
/// was most of what the lattice cost -- six seconds of a small planet's
/// eight, measured -- for the few hundred that touch a coast.
const COASTAL: f64 = 20.0;

const WET_SAMPLES: i32 = 12;
const SLOW_STEP: i32 = super::scale::SLOW_STEP;



/// What the flood raises a filled node over the one it came from, in
/// blocks: enough that every filled node has a lower neighbour, too little
/// for any river to notice.
const FILL_STEP: f64 = 1e-3;

/// How a great river's line is pushed about, so its links are not ruler lines
/// between nodes: once at the size of a link (a third of one deep, which
/// bends a link and never folds it), and once at the size of a river's own
/// meander (`EARTH_RIVERS[1].meander`, which a link on the smallest planet is
/// shorter than).
const LINK_BEND: (f64, f64) = (2.2, 0.2);
const MEANDER: (f64, f64) = (1_800.0, 150.0);

/// The great river of the Earth's orders: the widest a trunk gets.
pub(super) const GREAT: RiverOrder = EARTH_RIVERS[0];

/// The template the world's list carries for the great rivers: the widest
/// numbers (which every cull reads), marked as read off this graph.
pub(super) const TRUNK: RiverOrder = RiverOrder {
    catchment: Some(Network::Trunk),
    course: None,
    meander: None,
    ..GREAT
};

/// The links' "none".
const NO_LINK: u8 = u8::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Basin {
    /// Where the node is, in planet blocks, x round the lap.
    x: f64,
    z: f64,
    /// The broad country, filled (see the module note).
    ground: f64,
    /// Which of `AROUND` it drains to, or `NO_LINK` for the sea.
    down: u8,
    /// Nodes of country draining through it, itself included.
    area: u32,
    /// Whether a great river is drawn down its link.
    drawn: bool,
    /// Whether the node is the sea (or the ice at a pole): where the flood
    /// started, and where every link ends.
    sea: bool,
    /// Whether any drawn link is near enough that a column in this node's
    /// cell has to look for it: the cull.
    near: bool,
}

/// A planet's great rivers. See the module note.
#[derive(Debug, PartialEq)]
pub(super) struct Drainage {
    columns: i32,
    rows: i32,
    spacing: f64,
    /// The planet row of the lattice's southern edge: the south pole.
    south: f64,
    /// `START_KM2` and `FULL_KM2` in this lattice's nodes.
    start: u32,
    full: u32,
    /// How many cells round its own a column looks for a link.
    look: i32,
    nodes: Vec<Basin>,
}

impl Drainage {
    /// The node of cell `(i, k)`, `i` any whole number (round the lap), and
    /// how far its `x` is moved to be in `i`'s copy of the lap.
    fn at(&self, i: i32, k: i32) -> Option<(&Basin, f64)> {
        if !(0..self.rows).contains(&k) {
            return None;
        }
        let wrapped = i.rem_euclid(self.columns);
        let shift = f64::from(i - wrapped) * self.spacing;
        Some((&self.nodes[(k * self.columns + wrapped) as usize], shift))
    }

    /// How far from a river to a great river a node's country is, 0 .. 1.
    fn share(&self, area: u32) -> f64 {
        let span = (f64::from(self.full) / f64::from(self.start)).ln();
        ((f64::from(area.max(1)) / f64::from(self.start)).ln() / span).clamp(0.0, 1.0)
    }
}

/// Every planet's great rivers the process has made lately: a few, since a
/// process seldom draws more than one world at a time (a test draws two
/// editions side by side).
fn shared_drainage() -> &'static Mutex<Vec<(WorldKey, PlanetSlot)>> {
    static PLANETS: OnceLock<Mutex<Vec<(WorldKey, PlanetSlot)>>> = OnceLock::new();
    PLANETS.get_or_init(|| Mutex::new(Vec::new()))
}
const PLANETS_KEPT: usize = 4;

/// A planet's slot in the shared store: filled once, by whoever asks first.
type PlanetSlot = Arc<OnceLock<Arc<Drainage>>>;
/// A world and a column of it, and what was found there.
type LastColumn = Option<((WorldKey, i32, i32), Option<Reach>)>;
/// A link of great river as the maps and tests read it: from, to, and the
/// country drained in square kilometres.
#[cfg(test)]
pub(super) type TrunkLink = ((f64, f64), (f64, f64), f64);

thread_local! {
    /// The last planet's great rivers this thread read.
    static LAST_DRAINAGE: RefCell<Option<(WorldKey, Arc<Drainage>)>> = const { RefCell::new(None) };
    /// The last column asked, and its answer: the cut, the current, the
    /// coast and the networks' mouths ask one column in turn.
    static LAST: std::cell::Cell<LastColumn> = const { std::cell::Cell::new(None) };
}

impl RiverOrder {
    /// The great river `share` of the way from a river of the networks to
    /// the widest of the Earth's orders.
    pub(super) fn trunk_between(share: f64) -> RiverOrder {
        RiverOrder::blend(&RIVER, &GREAT, share, TRUNK)
    }
}

impl WorldGen {
    /// This planet's great rivers, made the first time anything asks.
    fn drainage(&self) -> Arc<Drainage> {
        let key = self.key();
        if let Some(kept) = LAST_DRAINAGE.with(|last| {
            last.borrow()
                .as_ref()
                .filter(|(at, _)| *at == key)
                .map(|(_, d)| d.clone())
        }) {
            return kept;
        }
        let cell = {
            let mut planets = shared_drainage()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match planets.iter().find(|(at, _)| *at == key) {
                Some((_, cell)) => cell.clone(),
                None => {
                    let cell = Arc::new(OnceLock::new());
                    planets.push((key, cell.clone()));
                    if planets.len() > PLANETS_KEPT {
                        planets.remove(0);
                    }
                    cell
                }
            }
        };
        let drainage = match cell.get() {
            Some(d) => d.clone(),
            None => {
                let started = std::time::Instant::now();
                let d = cell.get_or_init(|| Arc::new(self.build_drainage())).clone();
                note_wait(started.elapsed());
                d
            }
        };
        LAST_DRAINAGE.with(|last| *last.borrow_mut() = Some((key, drainage.clone())));
        drainage
    }

    /// Builds the planet's great rivers. See the module note.
    pub(super) fn build_drainage(&self) -> Drainage {
        let lap = self.lap().expect("great rivers on a planet");
        let circumference = lap.circumference();
        let spacing_blocks = (circumference / COLUMNS_MOST).max(SPACING_LEAST);
        let columns = circumference / spacing_blocks;
        let rows = columns / 2;
        let spacing = f64::from(spacing_blocks);
        let south = (-90.0 - f64::from(super::PLANET_ORIGIN_DEGREES)) * lap.blocks_per_degree();
        let cell_km2 = (spacing / 1000.0).powi(2);
        let start = ((START_KM2 / cell_km2).ceil() as u32).max(START_NODES);
        let full = ((FULL_KM2 / cell_km2).ceil() as u32).max(FULL_NODES).max(start * 2);
        let places: Vec<(f64, f64)> = (0..rows)
            .flat_map(|k| (0..columns).map(move |i| (i, k)))
            .map(|(i, k)| {
                let roll = hash2(i, k, self.seed.wrapping_add(0x7A_0C));
                let jitter = |bits: u32| (f64::from(bits & 0xFFFF) / 65_535.0 * 2.0 - 1.0) * JITTER;
                (
                    (f64::from(i) + 0.5 + jitter(roll)) * spacing,
                    south + (f64::from(k) + 0.5 + jitter(roll >> 16)) * spacing,
                )
            })
            .collect();
        let raw = in_parallel(&places, |&(x, z)| {
            let gx = (x.round() as i64).rem_euclid(i64::from(circumference)) as i32;
            let gz = z.round() as i32;
            self.with_exact_slow_forgotten(gx, gz, || self.broad_ground(gx, gz))
        });
        let count = places.len();
        let neighbours = |index: usize| {
            let (i, k) = ((index as i32) % columns, (index as i32) / columns);
            AROUND.iter().enumerate().filter_map(move |(d, &(dx, dz))| {
                let k = k + dz;
                (0..rows)
                    .contains(&k)
                    .then(|| (d, (k * columns + (i + dx).rem_euclid(columns)) as usize))
            })
        };
        // **Which links between two nodes of land cross water**: the country
        // halfway along, read for every pair of neighbouring land nodes. A
        // strait or a bay narrower than a link has land at both its nodes,
        // and a link across it was a great river drawn over the sea between
        // two shores -- exactly what this lattice exists to stop
        // (`no_great_river_cell_lies_in_the_sea_between_two_lands`). Such a
        // link is no link: the flood does not cross it and no river drains
        // down it. Four directions a node, so each pair is read once.
        let land = |index: usize| raw[index] > f64::from(SEA_LEVEL) + OUTLET;
        let height = |index: usize| raw[index];
        let lapped = f64::from(circumference);
        let pairs: Vec<(usize, usize, usize)> = (0..count)
            .filter(|&index| land(index))
            .flat_map(|index| {
                neighbours(index)
                    .filter(move |&(d, next)| d < 4 && land(next) && height(index).min(height(next)) < f64::from(SEA_LEVEL) + COASTAL)
                    .map(move |(d, next)| (index, d, next))
            })
            .collect();
        let crossings = in_parallel(&pairs, |&(index, _, next)| {
            let ((ax, az), (bx, bz)) = (places[index], places[next]);
            let dx = (bx - ax + lapped / 2.0).rem_euclid(lapped) - lapped / 2.0;
            let length = dx.hypot(bz - az);
            let samples = ((length / f64::from(SLOW_STEP)).ceil() as i32).clamp(2, WET_SAMPLES);
            (1..samples).any(|s| {
                let t = f64::from(s) / f64::from(samples);
                let snap = |v: f64| (v / f64::from(SLOW_STEP)).round() as i32 * SLOW_STEP;
                let gx = snap(ax + dx * t).rem_euclid(circumference);
                let gz = snap(az + (bz - az) * t);
                self.with_exact_slow_forgotten(gx, gz, || self.broad_ground(gx, gz)) <= f64::from(SEA_LEVEL) + SHORE
            })
        });
        let mut wet = vec![0u8; count];
        for (&(index, d, next), crosses) in pairs.iter().zip(crossings) {
            if crosses {
                wet[index] |= 1 << d;
                wet[next] |= 1 << ((d + 4) % 8);
            }
        }
        let wet = &wet;
        let neighbours = |index: usize| neighbours(index).filter(move |&(d, _)| wet[index] & (1 << d) == 0);
        // The flood, from the sea and from the poles (the ice is where the
        // lattice ends; nothing is drawn there that a player could follow).

        let sortable = |v: f64| {
            let bits = v.to_bits();
            if v.is_sign_negative() {
                !bits
            } else {
                bits | (1 << 63)
            }
        };
        let mut filled = vec![f64::INFINITY; count];
        let mut sea = vec![false; count];
        let mut settled = vec![false; count];
        let mut heap = BinaryHeap::new();
        for (index, &ground) in raw.iter().enumerate() {
            let k = index as i32 / columns;
            if ground <= f64::from(SEA_LEVEL) + OUTLET || k == 0 || k == rows - 1 {
                sea[index] = true;
                filled[index] = ground;
                heap.push(Reverse((sortable(ground), index)));
            }
        }
        while let Some(Reverse((_, index))) = heap.pop() {
            if settled[index] {
                continue;
            }
            settled[index] = true;
            for (_, next) in neighbours(index) {
                let brim = raw[next].max(filled[index] + FILL_STEP);
                if !settled[next] && brim < filled[next] {
                    filled[next] = brim;
                    heap.push(Reverse((sortable(brim), next)));
                }
            }
        }
        let mut nodes: Vec<Basin> = places
            .iter()
            .zip(&filled)
            .zip(&sea)
            .map(|((&(x, z), &ground), &sea)| Basin {
                x,
                z,
                ground,
                down: NO_LINK,
                area: 1,
                drawn: false,
                sea,
                near: false,
            })
            .collect();
        for index in 0..count {
            if sea[index] {
                continue;
            }
            let here = nodes[index];
            let mut best = (0.0, NO_LINK);
            for (d, next) in neighbours(index) {
                let there = &nodes[next];
                // The lap's seam: the neighbour's x a lap away, measured
                // the short way round.
                let lapped = f64::from(circumference);
                let dx = (there.x - here.x + lapped / 2.0).rem_euclid(lapped) - lapped / 2.0;
                let fall = (here.ground - there.ground) / dx.hypot(there.z - here.z);
                if fall > best.0 {
                    best = (fall, d as u8);
                }
            }
            nodes[index].down = best.1;
        }
        let below = |index: usize, node: &Basin| -> Option<usize> {
            (node.down != NO_LINK).then(|| {
                let (dx, dz) = AROUND[node.down as usize];
                let (i, k) = ((index as i32) % columns, (index as i32) / columns);
                ((k + dz) * columns + (i + dx).rem_euclid(columns)) as usize
            })
        };
        // Highest first: everything above a node has given it its count.
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|&a, &b| nodes[b].ground.total_cmp(&nodes[a].ground).then(a.cmp(&b)));
        for &index in &order {
            if let Some(down) = below(index, &nodes[index]) {
                nodes[down].area += nodes[index].area;
            }
        }
        let widest = GREAT.valley + spacing * LINK_BEND.1 + MEANDER.1;
        let look = (widest / spacing).ceil() as i32 + 1;
        for index in 0..count {
            let node = nodes[index];
            if node.down == NO_LINK || node.area < start {
                continue;
            }
            nodes[index].drawn = true;
            let (i, k) = ((index as i32) % columns, (index as i32) / columns);
            for dk in -look..=look {
                for di in -look..=look {
                    let kk = k + dk;
                    if (0..rows).contains(&kk) {
                        nodes[(kk * columns + (i + di).rem_euclid(columns)) as usize].near = true;
                    }
                }
            }
        }
        Drainage {
            columns,
            rows,
            spacing,
            south,
            start,
            full,
            look,
            nodes,
        }
    }

    /// Where a planet column stands to the nearest great river, or `None`
    /// where no great river's valley could reach it. Remembered for the
    /// last column.
    pub(super) fn trunk_reach(&self, gx: i32, gz: i32) -> Option<Reach> {
        let key = (self.key(), self.wrap_x(gx), gz);
        if let Some((at, reach)) = LAST.with(std::cell::Cell::get) {
            if at == key {
                return reach;
            }
        }
        let reach = self.trunk_reach_exact(self.wrap_x(gx), gz);
        LAST.with(|last| last.set(Some((key, reach))));
        reach
    }

    fn trunk_reach_exact(&self, gx: i32, gz: i32) -> Option<Reach> {
        let lap = self.lap()?;
        let drainage = self.drainage();
        let spacing = drainage.spacing;
        let (x, z) = (f64::from(gx), f64::from(gz));
        // A cheap first look, unbent: no drawn link anywhere near.
        let (ci, ck) = (
            (x / spacing).floor() as i32,
            ((z - drainage.south) / spacing).floor() as i32,
        );
        if !drainage.at(ci, ck).is_some_and(|(node, _)| node.near) {
            return None;
        }
        let bend = |wavelength: f64, depth: f64, shift: f64| {
            (
                lap.noise2(&self.warp_noise, x, z, 1.0 / wavelength, (shift, -shift)) * depth,
                lap.noise2(&self.warp_noise, x, z, 1.0 / wavelength, (-shift - 37.0, shift + 53.0)) * depth,
            )
        };
        let link = bend(spacing * LINK_BEND.0, spacing * LINK_BEND.1, 1_301.0);
        let meander = bend(MEANDER.0, MEANDER.1, 2_719.0);
        let (px, pz) = (x + link.0 + meander.0, z + link.1 + meander.1);
        let (ci, ck) = (
            (px / spacing).floor() as i32,
            ((pz - drainage.south) / spacing).floor() as i32,
        );
        let mut best: Option<(f64, Reach)> = None;
        for dk in -drainage.look..=drainage.look {
            for di in -drainage.look..=drainage.look {
                let Some((node, shift)) = drainage.at(ci + di, ck + dk) else {
                    continue;
                };
                if !node.drawn {
                    continue;
                }
                let (lx, lz) = AROUND[node.down as usize];
                let Some((down, down_shift)) = drainage.at(ci + di + lx, ck + dk + lz) else {
                    continue;
                };
                let (ax, az) = (node.x + shift, node.z);
                let (bx, bz) = (down.x + down_shift, down.z);
                let (ex, ez) = (bx - ax, bz - az);
                let length2 = ex * ex + ez * ez;
                let t = (((px - ax) * ex + (pz - az) * ez) / length2).clamp(0.0, 1.0);
                let (qx, qz) = (ax + ex * t, az + ez * t);
                let distance = (px - qx).hypot(pz - qz);
                let below = if down.drawn || down.down == NO_LINK { down.area } else { node.area };
                let share = lerp(drainage.share(node.area), drainage.share(below), t);
                let order = RiverOrder::trunk_between(share);
                if distance > order.valley {
                    continue;
                }
                let rank = distance / order.half_width;
                if best.is_some_and(|(known, _)| known <= rank) {
                    continue;
                }
                let ground = lerp(node.ground, down.ground, t);
                let fade = smoothstep(
                    f64::from(SEA_LEVEL) + order.fades.0,
                    f64::from(SEA_LEVEL) + order.fades.1,
                    ground,
                );
                // **A great river comes in from the networks, it does not
                // start at its full width**: its first link fades in over its
                // first half, where the networks' river that made it runs.
                let fed = AROUND.iter().any(|&(dx, dz)| {
                    drainage.at(ci + di + dx, ck + dk + dz).is_some_and(|(up, _)| {
                        up.drawn && AROUND[up.down as usize] == (-dx, -dz)
                    })
                });
                let spring = if fed { 1.0 } else { smoothstep(0.0, 0.5, t) };
                let length = length2.sqrt();
                let along = (ex / length, ez / length);
                let side = if ex * (pz - az) - ez * (px - ax) >= 0.0 { 1.0 } else { -1.0 };
                let fall = ((node.ground - down.ground) / length).max(0.0);
                best = Some((
                    rank,
                    Reach {
                        distance,
                        side,
                        share,
                        fade: fade * spring,
                        along,
                        fall,
                        toward: (qx - px, qz - pz),
                    },
                ));
            }
        }
        best.map(|(_, reach)| reach)
    }

    /// For a node of the networks at a planet column: the way from the
    /// column to the nearest point of a great river's line, if one runs near
    /// enough that the node stands at its water -- within the river's own
    /// half width and three quarters of a link of the networks, so a great
    /// river always has a node beside it on both banks however narrow it
    /// is, and where it is drawn at all. See `catchments::Node::mouth`.
    pub(super) fn trunk_mouth(&self, gx: i32, gz: i32) -> Option<(f64, f64)> {
        let reach = self.trunk_reach(gx, gz)?;
        let half = RiverOrder::trunk_between(reach.share).half_width;
        let near = half + 0.75 * f64::from(super::catchments::NODE);
        if reach.fade < 0.5 || reach.distance > near {
            return None;
        }
        // Toward the nearest point of the line, a few times over, keeping
        // the nearest to it reached. **More than once**, because the line is
        // bent (`LINK_BEND`, `MEANDER`) and a step read through a bend is a
        // step in the bent country: one step from a node a link away landed
        // up to forty blocks off the water, a brook ending on the bank of a
        // river thirty-five wide -- and one along the normal, past a link's
        // end, landed a hundred and seventy-five off it.

        let (mut x, mut z) = (f64::from(gx), f64::from(gz));
        let mut best = (reach.distance, x, z);
        let mut reach = reach;
        for _ in 0..4 {
            x += reach.toward.0;
            z += reach.toward.1;
            match self.trunk_reach(x.round() as i32, z.round() as i32) {
                Some(again) => reach = again,
                None => break,
            }
            if reach.distance < best.0 {
                best = (reach.distance, x, z);
            }
            if reach.distance < 2.0 {
                break;
            }
        }
        // Never on to dry ground: a node whose line could not be stood on
        // is no mouth, and its water goes on down the network.
        let (distance, x, z) = best;
        (distance < 0.5 * half).then(|| (x - f64::from(gx), z - f64::from(gz)))
    }

    /// The great rivers as a picture's caption reads them: for each node of
    /// the lattice that draws one, where it is, where its link goes, and how
    /// much country it drains in square kilometres. For the maps and the
    /// tests.
    #[cfg(test)]
    pub(super) fn trunk_links(&self) -> Vec<TrunkLink> {
        let drainage = self.drainage();
        let km2 = (drainage.spacing / 1000.0).powi(2);
        let mut out = Vec::new();
        for k in 0..drainage.rows {
            for i in 0..drainage.columns {
                let (node, _) = drainage.at(i, k).expect("a node");
                if !node.drawn {
                    continue;
                }
                let (lx, lz) = AROUND[node.down as usize];
                let (down, shift) = drainage.at(i + lx, k + lz).expect("a node below");
                out.push(((node.x, node.z), (down.x + shift, down.z), f64::from(node.area) * km2));
            }
        }
        out
    }

    /// The great rivers' lattice as the tests walk it: for every node, the
    /// node it drains to, whether it is the sea, whether a great river is
    /// drawn down its link, and its count of country.
    #[cfg(test)]
    pub(super) fn trunk_nodes(&self) -> Vec<(Option<usize>, bool, bool, u32)> {
        let drainage = self.drainage();
        let columns = drainage.columns;
        drainage
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let down = (node.down != NO_LINK).then(|| {
                    let (dx, dz) = AROUND[node.down as usize];
                    let (i, k) = ((index as i32) % columns, (index as i32) / columns);
                    ((k + dz) * columns + (i + dx).rem_euclid(columns)) as usize
                });
                (down, node.sea, node.drawn, node.area)
            })
            .collect()
    }

    /// A planet's great-river lattice built from nothing, for the tests that
    /// hold two builds against each other.
    #[cfg(test)]
    pub(super) fn drainage_fresh(&self) -> Drainage {
        self.build_drainage()
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
