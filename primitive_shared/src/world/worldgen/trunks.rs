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
//! ## On a globe
//!
//! A globe's row is a ring of its parallel (`Wrap::rings`), shorter than
//! the equator's lap, and its column `x` is a longitude only through
//! `longitude_lap`. The lattice laid at columns of the lap, as it is on a
//! cylinder, read a node past half a ring as a column of its row's ring --
//! another longitude, country the row's other nodes had already read -- and
//! counted a polar cell, a sixteenth of the ground of an equator's cell on
//! Small, as much country as the equator's.
//!
//! So on a globe **the lattice is laid in longitude**: a node's `x` is its
//! longitude in blocks of the equator (the *frame*), the same `columns`
//! round every row, and
//!
//! * the country under a node is read at its row's column of that longitude
//!   (`trunk_column`, the one way out of the frame);
//! * a column asked about enters the frame through its longitude
//!   (`trunk_frame`, the one way in: `trunk_reach` and `delta_at`), and is
//!   never converted again past that;
//! * every distance east-west -- a link's fall, the strait check's samples,
//!   a mouth's fetch and bay, a column's distance to a link -- is the
//!   frame's times the row's parallel over the equator (`trunk_squash`):
//!   the ground's own blocks;
//! * each node's country is counted at its row's share of an equator's cell
//!   (`Drainage::unit`), so a basin is its area on the ball and a river
//!   rising in the high north is no wider for its narrow cells;
//! * the bend is read on the ball (`trunk_bend`).
//!
//! A column's distance to a link is measured in a chart of the ground round
//! the column, the frame times the column's own row's squash. Rejected:
//! **each node at its own row's column**, the links in the walked grid's
//! blocks. The walked grid shears away from the landing meridian (the
//! plan's "shear"), and a lattice laid on it leans with it: a river half a
//! planet from home would have been drawn across the slant of the
//! continents it drains, and its row-to-row neighbours a ring's difference
//! apart at the far meridian. In the chart a river lies where its country
//! is, as the slow fields read it.
//!
//! On a cylinder the squash is one, the unit is one, and the frame is the
//! column: every number the lattice made is the number it made before
//! (`every_older_edition_draws_its_chunks_to_the_block_as_before`).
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
//! ## Its line, its valley and its mouth
//!
//! A great river is laid as the networks' channels are, a curve round every
//! node from the middle of one link to the middle of the next
//! (`valleys::Piece`): the 512-block lattice's forty-five-degree zigzag was
//! the plainest crack on the planet's map. Its valley is the water's
//! (`valleys::Valley`). Where it meets the sea it ends as the coast and the
//! plates let it (`Mouth`): a delta on a low passive coast, an estuary where
//! the sea came up it.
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

use super::catchments::{in_parallel_on, note_wait, Reach, Span, AROUND, JITTER, RIVER};
use super::valleys::{mid, reached, Piece, Valley};
use super::scale::{Network, RiverOrder, EARTH_RIVERS};
use super::{hash2, smoothstep, WorldGen, WorldKey, SEA_LEVEL};

/// **How many threads a planet's great rivers are read on: every core.**
///
/// They were read on `catchments::build_threads` -- half the machine, the
/// rest left to the chunk workers -- which is right for a drainage region,
/// built while chunks of the regions already built are being made, and
/// wrong here: the great rivers are a planet's, built once a process, and
/// every chunk of it waits on them (`drainage`). A new world builds them
/// with nothing else running, and a world reopened in a fresh game builds
/// them under its first chunk, every chunk worker blocked on the answer.
/// Measured on the Earth-sized globe, seed 4242, `--profile quick`, this
/// four-core machine: see `CHANGELOG.md`, «Загрузка мира», for the before
/// and after.
fn great_river_threads() -> usize {
    #[cfg(test)]
    if let Some(threads) = GREAT_RIVER_THREADS.with(std::cell::Cell::get) {
        return threads;
    }
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

#[cfg(test)]
thread_local! {
    /// The threads `great_river_threads` answers on this thread, for the
    /// test that holds one thread's rivers against every core's.
    pub(super) static GREAT_RIVER_THREADS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// The finest the great rivers' lattice is laid, in blocks: four of the
/// networks' nodes, so a great river's link is never a link of theirs. And
/// how many nodes it has round the lap at the most: the smallest planet is
/// laid at the finest (128 round), every larger one at this many.
const SPACING_LEAST: i32 = 4 * super::catchments::NODE;
const COLUMNS_MOST: i32 = 256;

/// A cell of the equator's ground in a globe's counts (`Drainage::unit`):
/// fine enough that the least ring's cells (a sixteenth of the equator's on
/// Small) still count sixty-four, and coarse enough that the Earth's whole
/// lattice, thirty-two thousand nodes at a thousand and twenty-four, is under
/// a hundredth of a `u32`.
pub(super) const GLOBE_UNIT: u32 = 1024;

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

/// **How much of the polar cap a node stands in before it is an outlet**,
/// as the sea is: the ice sheet is where a great river ends, not country it
/// runs over.
///
/// The lattice used to stop at its first and last rows only, and every node
/// of an ice-capped continent between was land: the flood ran up onto the
/// sheet, the sheet's dome drained down across it, and a great river two
/// hundred blocks wide was cut through the ice toward the margin -- the blue
/// channel across the white of the first `whole_region.png`. A river of
/// meltwater rises *at* the margin, which is where the links into these
/// nodes now end; the channel itself is let go under the sheet
/// (`catchments::network_cut`), so the last link stops at the ice's front.
/// Half the cap: its broad front, not the pack's floes over the sea, which
/// are the sea already.
const ON_THE_CAP: f64 = 0.5;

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
    /// Whether the node is under the polar cap (`planet::polar_cap`): a
    /// sea to the flood, and no sea a mouth is laid into. See `ON_THE_CAP`.
    ice: bool,
    /// Whether any drawn link is near enough that a column in this node's
    /// cell has to look for it: the cull.
    near: bool,
    /// The mouth its water leaves by (`Drainage::mouths`), or `NO_MOUTH`:
    /// for an estuary's funnel up the river.
    mouth: u16,
    /// The delta whose fan reaches into this node's cell, or `NO_MOUTH`.
    delta: u16,
}

/// The mouths' "none".
const NO_MOUTH: u16 = u16::MAX;

/// A planet's great rivers. See the module note.
#[derive(Debug, PartialEq)]
pub(super) struct Drainage {
    columns: i32,
    rows: i32,
    spacing: f64,
    /// The planet row of the lattice's southern edge: the south pole.
    south: f64,
    /// `START_KM2` and `FULL_KM2` in this lattice's nodes, counted in
    /// `unit`s.
    start: u32,
    full: u32,
    /// What one cell of the equator's ground counts for in a node's `area`:
    /// one on a cylinder, where every cell is that much ground, and
    /// `GLOBE_UNIT` on a globe, where a cell of a row counts `GLOBE_UNIT`
    /// times its parallel's share of the equator (see "On a globe").
    unit: u32,
    /// How many cells round its own a column looks for a link.
    look: i32,
    nodes: Vec<Basin>,
    /// The planet's lap, in blocks.
    lap: f64,
    /// Every great river's mouth that is a delta or an estuary.
    mouths: Vec<Mouth>,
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
        // **What a cell of each row is, on the ground** (see "On a
        // globe"): its parallel's share of the equator, and what it counts
        // for in the basins. One and one on a cylinder, so its counts and
        // its geometry are the ones they always were, to the bit.
        let globe = self.globe();
        let unit = if globe { GLOBE_UNIT } else { 1 };
        let (start, full) = (start * unit, full * unit);
        let squash: Vec<f64> = (0..rows).map(|k| self.trunk_squash(south + (f64::from(k) + 0.5) * spacing)).collect();
        let weight: Vec<u32> = squash
            .iter()
            .map(|&s| if globe { ((s * f64::from(GLOBE_UNIT)).round() as u32).max(1) } else { 1 })
            .collect();
        let squash = &squash;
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
        let raw = in_parallel_on(&places, great_river_threads(), |&(x, z)| {
            let gx = self.trunk_column(x, z);
            let gz = z.round() as i32;
            self.with_exact_slow_forgotten(gx, gz, || (self.broad_ground(gx, gz), self.polar_cap(gx, gz) >= ON_THE_CAP))
        });
        let (raw, ice): (Vec<f64>, Vec<bool>) = raw.into_iter().unzip();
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
        let land = |index: usize| raw[index] > f64::from(SEA_LEVEL) + OUTLET && !ice[index];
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
        let crossings = in_parallel_on(&pairs, great_river_threads(), |&(index, _, next)| {
            let ((ax, az), (bx, bz)) = (places[index], places[next]);
            let dx = (bx - ax + lapped / 2.0).rem_euclid(lapped) - lapped / 2.0;
            let s = 0.5 * (squash[index / columns as usize] + squash[next / columns as usize]);
            let length = (dx * s).hypot(bz - az);
            let samples = ((length / f64::from(SLOW_STEP)).ceil() as i32).clamp(2, WET_SAMPLES);
            (1..samples).any(|s| {
                let t = f64::from(s) / f64::from(samples);
                let snap = |v: f64| (v / f64::from(SLOW_STEP)).round() as i32 * SLOW_STEP;
                let gz = snap(az + (bz - az) * t);
                // On a globe the point is snapped in the frame, to a point
                // of the slow lattice -- which lies in longitude there
                // (`scale::slow_in_longitude`) -- and only then taken to
                // its row's column. Snapped as a walked column, it fell
                // between the lattice's points, where the blend a chunk
                // reads and the field part most: seed 1337 had a link end
                // on a speck of land with deep sea thirty blocks off its
                // line (step 2c).
                let gx = if globe {
                    self.trunk_column(f64::from(snap(ax + dx * t)), f64::from(gz))
                } else {
                    snap(ax + dx * t).rem_euclid(circumference)
                };
                self.shore_base(gx, gz) <= f64::from(SEA_LEVEL) + SHORE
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
            if ground <= f64::from(SEA_LEVEL) + OUTLET || ice[index] || k == 0 || k == rows - 1 {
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
            .zip(&ice)
            .map(|(((&(x, z), &ground), &sea), &ice)| Basin {
                x,
                z,
                ground,
                down: NO_LINK,
                area: 1,
                drawn: false,
                sea,
                ice,
                near: false,
                mouth: NO_MOUTH,
                delta: NO_MOUTH,
            })
            .collect();
        for (index, node) in nodes.iter_mut().enumerate() {
            node.area = weight[index / columns as usize];
        }
        for index in 0..count {
            if sea[index] {
                continue;
            }
            let here = nodes[index];
            let mut best = (0.0, NO_LINK);
            for (d, next) in neighbours(index) {
                let there = &nodes[next];
                // The lap's seam: the neighbour's x a lap away, measured
                // the short way round -- and on a globe, east-west in the
                // blocks of the two rows' parallels, not of the equator's.
                let lapped = f64::from(circumference);
                let dx = (there.x - here.x + lapped / 2.0).rem_euclid(lapped) - lapped / 2.0;
                let s = 0.5 * (squash[index / columns as usize] + squash[next / columns as usize]);
                let fall = (here.ground - there.ground) / (dx * s).hypot(there.z - here.z);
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
        // A column reads the curve round the node a link falls into
        // (`valleys::Piece`), a node further than the link's own: one more.
        let ring = look + 1;
        for index in 0..count {
            let node = nodes[index];
            if node.down == NO_LINK || node.area < start {
                continue;
            }
            nodes[index].drawn = true;
            let (i, k) = ((index as i32) % columns, (index as i32) / columns);
            for dk in -ring..=ring {
                let kk = k + dk;
                if !(0..rows).contains(&kk) {
                    continue;
                }
                // A row's cells are its parallel's share of a cell wide:
                // as many more of them east and west as it is narrower.
                let wide = widen(ring, squash[kk as usize], columns);
                for di in -wide..=wide {
                    nodes[(kk * columns + (i + di).rem_euclid(columns)) as usize].near = true;
                }
            }
        }
        let mouths = self.great_mouths(&mut nodes, &raw, (columns, rows, south), spacing, (start, full), (circumference, squash, &weight));
        Drainage {
            columns,
            rows,
            spacing,
            south,
            start,
            full,
            unit,
            look,
            nodes,
            lap: f64::from(circumference),
            mouths,
        }
    }

    /// **The great rivers' mouths**, judged once a planet: a delta or an
    /// estuary where a great river meets the sea (`Mouth`), its funnel
    /// marked up the river and its fan on the cells it reaches.
    #[allow(clippy::too_many_arguments)]
    fn great_mouths(
        &self,
        nodes: &mut [Basin],
        raw: &[f64],
        (columns, rows, south): (i32, i32, f64),
        spacing: f64,
        (start, full): (u32, u32),
        (circumference, squash, weight): (i32, &[f64], &[u32]),
    ) -> Vec<Mouth> {
        let lap = f64::from(circumference);
        let row = |index: usize| index / columns as usize;
        let sea = f64::from(SEA_LEVEL);
        let share = |area: u32| {
            let span = (f64::from(full) / f64::from(start)).ln();
            ((f64::from(area.max(1)) / f64::from(start)).ln() / span).clamp(0.0, 1.0)
        };
        let wrap = |x: f64| (x.round() as i64).rem_euclid(i64::from(circumference)) as i32;
        let below = |index: usize, node: &Basin| -> Option<usize> {
            (node.down != NO_LINK).then(|| {
                let (dx, dz) = AROUND[node.down as usize];
                let (i, k) = ((index as i32) % columns, (index as i32) / columns);
                ((k + dz) * columns + (i + dx).rem_euclid(columns)) as usize
            })
        };
        let wet = |q: (f64, f64)| {
            let (rx, rz) = self.trunk_unbend(spacing, q.0, q.1);
            self.shore_base(self.trunk_column(rx, rz), rz.round() as i32)
        };
        // **What each great river carries down**: the rain over its basin
        // and how high the basin stands, gathered down the drawn network
        // from its heads. Rain is read at the drawn nodes only, each for the
        // country that joins the river there and not through a drawn
        // tributary -- the basin's own mean, at the cost of a few thousand
        // readings a planet rather than one a node of the lattice.
        let drawn: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].drawn).collect();
        let wetness = {
            let nodes = &*nodes;
            super::catchments::in_parallel_on(&drawn, great_river_threads(), |&i| {
                let n = nodes[i];
                self.humidity(self.trunk_column(n.x, n.z), n.z.round() as i32)
            })
        };
        let mut fed = vec![0u32; nodes.len()];
        for &i in &drawn {
            if let Some(down) = below(i, &nodes[i]) {
                if nodes[down].drawn {
                    fed[down] += nodes[i].area;
                }
            }
        }
        // (rain gathered, highest ground), highest node first so every node
        // has had its tributaries' before it passes its own on.
        let mut basin = vec![(0.0f64, f64::NEG_INFINITY); nodes.len()];
        let mut high: Vec<(usize, f64)> = drawn.iter().copied().zip(wetness).collect();
        high.sort_by(|a, b| nodes[b.0].ground.total_cmp(&nodes[a.0].ground).then(a.0.cmp(&b.0)));
        for &(i, wet) in &high {
            let own = f64::from(nodes[i].area.saturating_sub(fed[i]));
            basin[i].0 += own * runoff(wet);
            basin[i].1 = basin[i].1.max(raw[i]);
            if let Some(down) = below(i, &nodes[i]) {
                if nodes[down].drawn {
                    let (rain, top) = basin[i];
                    basin[down].0 += rain;
                    basin[down].1 = basin[down].1.max(top);
                }
            }
        }
        // A lattice point's node, for the fetch: the jitter keeps a node
        // within its cell, so the cell is the node near enough.
        let cell_at = |x: f64, z: f64| -> Option<&Basin> {
            let k = ((z - south) / spacing).floor() as i32;
            (0..rows).contains(&k).then(|| {
                let i = ((x / spacing).floor() as i32).rem_euclid(columns);
                &nodes[(k * columns + i) as usize]
            })
        };
        let open_sea = |n: &Basin| n.sea && !n.ice && n.ground <= sea + OUTLET;
        let mut judged = Vec::new();
        for index in 0..nodes.len() {
            let node = nodes[index];
            if !node.drawn {
                continue;
            }
            let Some(down) = below(index, &node) else {
                continue;
            };
            // No delta or estuary into the ice: the river ends at the
            // sheet's front, which has no sea for a fan to build out over
            // nor a tide to scour a funnel (`ON_THE_CAP`).
            if !nodes[down].sea || nodes[down].ice {
                continue;
            }
            let (ax, az) = (node.x, node.z);
            // East-west in the blocks of the river's own parallel (one on a
            // cylinder): the way out, the fetch and the bay are the ground's
            // own directions and distances, and only `cell_at` is in the
            // lattice's longitude.
            let s = squash[row(index)];
            let dx = (nodes[down].x - ax + lap / 2.0).rem_euclid(lap) - lap / 2.0;
            let dz = nodes[down].z - az;
            let length = (dx * s).hypot(dz);
            let along = (dx * s / length, dz / length);
            // **The fetch**: open water along each heading out to sea, in
            // links, to `FETCH` -- read from the river's last node of land.
            // **Past an island, not stopped by one**: a swell bends round a
            // skerry a link across and comes on, and only a shore two links
            // deep is a lee. Stopped at the first node of land, every mouth
            // of a small planet's island-strewn coasts read as a millpond --
            // waves of nought to a quarter, and every delta a bird's foot.
            let fetch = |turn: f64| {
                let (sin, cos) = f64::sin_cos(turn);
                let way = (along.0 * cos - along.1 * sin, along.0 * sin + along.1 * cos);
                let (mut open, mut ashore) = (0, 0);
                for step in 1..=FETCH {
                    let r = f64::from(step) * spacing;
                    if cell_at(ax + way.0 * r / s, az + way.1 * r).is_some_and(open_sea) {
                        open += 1;
                        ashore = 0;
                    } else {
                        ashore += 1;
                        if ashore >= 2 {
                            break;
                        }
                    }
                }
                (f64::from(open) / f64::from(FETCH), way)
            };
            let degrees = self.degrees_north(az.round() as i32);
            let (we, wn) = super::planet::prevailing_wind(degrees);
            let wind = we.hypot(wn).max(1e-6);
            // Wave energy: the open water the coast faces, each heading
            // counted more where the prevailing wind blows in off it (a
            // swell from far storms reaches a lee coast too, at less), and
            // more in the storm belts of the forties and fifties.
            let storms = 0.65 + 0.35 * smoothstep(35.0, 48.0, degrees.abs()) * smoothstep(68.0, 58.0, degrees.abs());
            let mut wave = 0.0;
            let mut ways = 0.0;
            for n in -4..=4 {
                let (open, way) = fetch(f64::from(n) * 0.35);
                let onshore = (-(we * way.0 + wn * way.1) / wind).max(0.0);
                let facing = 1.0 - 0.5 * (f64::from(n) / 4.0).abs();
                wave += facing * open * (0.45 + 0.55 * onshore);
                ways += facing;
            }
            let wave = (wave / ways * storms).clamp(0.0, 1.0);
            // The tide: the ocean's tide comes in only where the sea is open
            // to an ocean (`reach_of_sea`), and is raised where it is pushed
            // into a funnel -- open water ahead, land close on both hands --
            // and over a broad shallow shelf; an amphidromic point (a place
            // the tide wheels round and hardly rises) is the roll.
            let ocean = smoothstep(0.15, 0.8, self.reach_of_sea(down, nodes, (columns, rows), weight));
            //
            // **The funnel is a bay's widths**, read across the river's way
            // out at one and at four links: open water to either hand until
            // land, to `BAY_SIDE` each way. Narrow at the mouth and wider out,
            // with the sea open ahead, is the Severn's and the Fundy's shape,
            // which piles the tide up as it narrows. Rejected first: the
            // fetch along the shore either side, which on any straight coast
            // is land at once -- and read every straight coast as a funnel.
            let ahead = fetch(0.0).0;
            let width = |out: f64| {
                let centre = (ax + along.0 * out * spacing / s, az + along.1 * out * spacing);
                let side = |hand: f64| {
                    (1..=BAY_SIDE)
                        .take_while(|&step| {
                            let r = f64::from(step) * spacing * hand;
                            cell_at(centre.0 - along.1 * r / s, centre.1 + along.0 * r).is_some_and(open_sea)
                        })
                        .count() as f64
                };
                (side(1.0) + side(-1.0)) / f64::from(2 * BAY_SIDE)
            };
            let (narrows, opens) = (width(1.0), width(4.0));
            let funnel = (ahead * (1.0 - narrows) * (0.4 + 0.6 * ((opens - narrows) * 3.0).clamp(0.0, 1.0))).clamp(0.0, 1.0);
            let shelf = smoothstep(-40.0, -12.0, raw[down] - sea);
            let wheel = f64::from(hash2(wrap(ax), az.round() as i32, self.seed.wrapping_add(0x71DE)) % 1000) / 1000.0;
            let tide = (ocean * (0.1 + 0.55 * funnel + 0.2 * shelf + 0.3 * wheel)).clamp(0.0, 1.0);
            let flow = share(node.area);
            let (rain, top) = basin[index];
            let wet = rain / f64::from(node.area.max(1));
            let relief = smoothstep(10.0, 90.0, top - sea);
            // Sediment supply, as Milliman and Syvitski's rivers carry it:
            // the size of the basin (as `flow` reads it, already its log),
            // how high it stands, and the water that runs off it.
            let supply = flow * (0.45 + 0.55 * relief) * (0.35 + 0.65 * wet);
            judged.push((index, down, along, flow, supply, wave, tide));
        }
        let mut mouths = Vec::new();
        for (index, down, along, flow, supply, wave, tide) in judged {
            let node = nodes[index];
            let (ax, az) = (node.x, node.z);
            let s = squash[row(index)];
            let dx = (nodes[down].x - ax + lap / 2.0).rem_euclid(lap) - lap / 2.0;
            let dz = nodes[down].z - az;
            // Where the line meets the coast: the first point along the
            // link, as the bent line lays it on the real ground, at the sea.
            let mut apex = (ax + dx, az + dz);
            for step in 0..=32 {
                let t = f64::from(step) / 32.0;
                let q = (ax + dx * t, az + dz * t);
                if wet(q) <= sea + SHORE {
                    apex = q;
                    break;
                }
            }
            let arc = self.planet_continents(self.trunk_column(ax, az), az.round() as i32).map_or(0.0, |c| c.arc);
            let half_width = RiverOrder::trunk_between(flow).half_width;
            let low = raw[index] < sea + LOW_COAST;
            let Judged { mut kind, form } = judge_mouth(Shore { flow, arc, low, supply, wave, tide });
            let full = (FAN.0 + (FAN.1 - FAN.0) * smoothstep(DELTA_SHARE, 1.0, flow)) * form.reach();
            let mut reach = full;
            let mut rays = Vec::new();
            if kind == MouthKind::Delta {
                // **Every distributary runs out into open water**: each is
                // laid only if the sea floor past the fan's furthest reach,
                // on its own heading, is the sea's -- a channel aimed at a
                // headland would end in a ditch.
                //
                // **A bay's head gets a smaller fan, not none**: tried at its
                // full reach first and then shorter, as the Volga's and the
                // Ebro's are hemmed by their coasts. At the full reach only,
                // a river at the head of a bay -- the calmest water on the
                // planet, the most delta-prone mouth there is -- found no
                // open sea two kilometres out and was turned into an
                // estuary: one delta in fifty-seven mouths.
                let (i, k) = ((index as i32) % columns, (index as i32) / columns);
                let roll = hash2(i, k, self.seed.wrapping_add(0xDE17A));
                let unit = |shift: u32| f64::from((roll >> shift) & 0xFF) / 255.0;
                let count = form.channels(roll);
                for shrink in BAY_HEAD {
                    reach = full * shrink;
                    rays.clear();
                    for n in 0..count {
                        let heading = match n {
                            0 => 0.0,
                            1 => -(0.35 + 0.25 * unit(8)),
                            2 => 0.35 + 0.25 * unit(16),
                            3 => -(0.7 + 0.25 * unit(24)),
                            _ => 0.7 + 0.25 * unit(4),
                        };
                        let (sin, cos) = f64::sin_cos(heading);
                        let way = (along.0 * cos - along.1 * sin, along.0 * sin + along.1 * cos);
                        // ...and only across low ground or the sea on its way
                        // there, with the room either side its wandering takes
                        // (`delta_column`): a channel laid over an island cut a
                        // canyon through it.
                        let point = |r: f64, aside: f64| {
                            let (sin, cos) = f64::sin_cos(aside);
                            let w = (way.0 * cos - way.1 * sin, way.0 * sin + way.1 * cos);
                            (apex.0 + w.0 * r / s, apex.1 + w.1 * r)
                        };
                        let out = (13..=22).map(|tenth| reach * f64::from(tenth) / 10.0).find(|&r| {
                            [r, r + 0.1 * reach].iter().all(|&r| wet(point(r, 0.0)) <= sea - 2.0)
                                && (5..=(r / reach * 10.0) as i32).all(|tenth| {
                                    let along = reach * f64::from(tenth) / 10.0;
                                    [-0.15, 0.0, 0.15].iter().all(|&aside| wet(point(along, aside)) <= sea + SHORE)
                                })
                        });
                        match out {
                            Some(r) => rays.push((heading, r + 0.1 * reach)),
                            // The river's own way out blocked at this reach.
                            None if n == 0 => break,
                            None => {}
                        }
                    }
                    if rays.first().is_some_and(|&(heading, _)| heading == 0.0) && rays.len() >= 2 {
                        break;
                    }
                }
                // Blocked at every reach: a drowned valley in a closed bay,
                // which is an estuary.
                if rays.first().is_none_or(|&(heading, _)| heading != 0.0) || rays.len() < 2 {
                    kind = MouthKind::Estuary;
                    rays.clear();
                    reach = full;
                }
            }
            // A plain mouth is kept only for a river big enough to have been
            // a delta or an estuary: the waves' coast, for the maps' count.
            if (kind == MouthKind::Plain && flow < ESTUARY_SHARE) || mouths.len() >= usize::from(NO_MOUTH) {
                continue;
            }
            let at = mouths.len() as u16;
            nodes[index].mouth = at;
            if kind == MouthKind::Delta {
                // Round the river's last node, which the apex is within a
                // link of: the fan, the bend, and that link.
                let span = ((reach * 1.8 + spacing * LINK_BEND.1 + MEANDER.1) / spacing).ceil() as i32 + 2;
                let (i, k) = ((index as i32) % columns, (index as i32) / columns);
                for dk in -span..=span {
                    let kk = k + dk;
                    if !(0..rows).contains(&kk) {
                        continue;
                    }
                    for di in -widen(span, squash[kk as usize], columns)..=widen(span, squash[kk as usize], columns) {
                        let cell = (kk * columns + (i + di).rem_euclid(columns)) as usize;
                        if nodes[cell].delta == NO_MOUTH {
                            nodes[cell].delta = at;
                        }
                    }
                }
            }
            mouths.push(Mouth {
                kind,
                form,
                apex,
                along,
                reach,
                half_width,
                rays,
                flow,
                arc,
                coast: raw[index] - sea,
                shelf: raw[down] - sea,
                supply,
                wave,
                tide,
            });
        }
        // Up each river from its mouth: the lowest node first, so a node's
        // link below is settled before it.
        let mut order: Vec<usize> = (0..nodes.len()).filter(|&i| nodes[i].drawn).collect();
        order.sort_by(|&a, &b| nodes[a].ground.total_cmp(&nodes[b].ground).then(a.cmp(&b)));
        for index in order {
            if nodes[index].mouth != NO_MOUTH {
                continue;
            }
            if let Some(down) = below(index, &nodes[index]) {
                if nodes[down].drawn {
                    nodes[index].mouth = nodes[down].mouth;
                }
            }
        }
        mouths
    }

    /// **How open to an ocean the sea at a node is**, 0 .. 1: the open sea
    /// reached from it across the lattice, as a share of `OCEAN_SHARE` of
    /// the planet. An ocean's tide is raised by a basin an ocean wide; an
    /// inland sea -- the Mediterranean, the Black Sea, the Baltic -- has
    /// next to none, and the Nile, the Danube and the Volga built their
    /// deltas there for that reason as much as any other.
    ///
    /// On a globe a node counts its row's `weight`, as the basins do: a
    /// polar sea of narrow cells is not an ocean for having many of them.
    fn reach_of_sea(&self, from: usize, nodes: &[Basin], (columns, rows): (i32, i32), weight: &[u32]) -> f64 {
        let total: u64 = weight.iter().map(|&w| u64::from(w)).sum::<u64>() * columns as u64;
        let enough = (total as f64 * OCEAN_SHARE).ceil() as u64;
        let open = |n: &Basin| n.sea && !n.ice && n.ground <= f64::from(SEA_LEVEL) + OUTLET;
        if !open(&nodes[from]) {
            return 0.0;
        }
        let mut seen = vec![false; nodes.len()];
        let mut queue = std::collections::VecDeque::from([from]);
        seen[from] = true;
        let mut count = 0;
        while let Some(index) = queue.pop_front() {
            let (i, k) = ((index as i32) % columns, (index as i32) / columns);
            count += u64::from(weight[k as usize]);
            if count >= enough {
                return 1.0;
            }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let kk = k + dz;
                if !(0..rows).contains(&kk) {
                    continue;
                }
                let next = (kk * columns + (i + dx).rem_euclid(columns)) as usize;
                if !seen[next] && open(&nodes[next]) {
                    seen[next] = true;
                    queue.push_back(next);
                }
            }
        }
        count as f64 / enough as f64
    }

    /// Where a planet column stands to the nearest great river, or `None`
    /// where no great river's valley could reach it. Remembered for the
    /// last column.
    ///
    /// **The one way in from a column** (with `delta_at`): the column is
    /// taken to the lattice's frame here (`trunk_frame`) and nowhere after,
    /// so no answer is a longitude converted twice. On a globe the column is
    /// the caller's as it stands -- a column taken round the equator's lap
    /// first is another longitude of its row.
    pub(super) fn trunk_reach(&self, gx: i32, gz: i32) -> Option<Reach> {
        let gx = if self.globe() { gx } else { self.wrap_x(gx) };
        let key = (self.key(), gx, gz);
        if let Some((at, reach)) = LAST.with(std::cell::Cell::get) {
            if at == key {
                return reach;
            }
        }
        let reach = self.trunk_reach_exact(self.trunk_frame(gx, gz), f64::from(gz), self.trunk_squash(f64::from(gz)));
        LAST.with(|last| last.set(Some((key, reach))));
        reach
    }

    /// **Whether the broad country at a lattice point of the slow fields is
    /// the sea**, for the strait check, without the broad country.
    ///
    /// `broad_ground` is the coast's spline (`base`) plus the relief, the
    /// ranges and the rolling land, each times `land` -- which is nought
    /// wherever `base` is at or under a block over the sea, and every one of
    /// which is never negative (`a_shore_reads_the_same_off_the_coast_alone`).
    /// So the broad country is under `SEA_LEVEL + SHORE` exactly where the
    /// spline alone is, and the spline needs the plates' basin and one
    /// two-octave field -- not the highland, whose rain shadow alone reads
    /// the plates three times more. The strait check was most of what a
    /// planet's great rivers cost (nine to fourteen seconds a small planet),
    /// and every answer it gives is the one it gave.
    pub(super) fn shore_base(&self, gx: i32, gz: i32) -> f64 {
        let basin = match self.planet_continents(gx, gz) {
            Some(continents) => continents.basin,
            None => self.with_exact_slow_forgotten(gx, gz, || self.basin(gx, gz)),
        };
        self.coast_profile(self.open_sea(gx, gz, basin), basin)
    }

    /// How far the great rivers' line is pushed about at a planet column:
    /// once at the size of a link and once at a meander's (`LINK_BEND`,
    /// `MEANDER`).
    ///
    /// `(x, z)` is in the lattice's frame and the push is in blocks of the
    /// ground. **On a globe the noise is read on the ball**, so a meander is
    /// as long east-west as north-south at every latitude: read in the
    /// frame, whose east-west is the equator's, a sixtieth parallel's
    /// meanders would be half as long across as along.
    fn trunk_bend(&self, spacing: f64, x: f64, z: f64) -> (f64, f64) {
        let Some(lap) = self.lap() else {
            return (0.0, 0.0);
        };
        let ball = self.globe().then(|| {
            let longitude = x / f64::from(lap.circumference()) * std::f64::consts::TAU;
            super::plates::ball_point(longitude, self.degrees_north(z.round() as i32).to_radians())
        });
        let read = |frequency: f64, shift: (f64, f64)| match ball {
            Some(point) => lap.noise_on_ball(&self.warp_noise, point, frequency, shift),
            None => lap.noise2(&self.warp_noise, x, z, frequency, shift),
        };
        let bend = |wavelength: f64, depth: f64, shift: f64| {
            (
                read(1.0 / wavelength, (shift, -shift)) * depth,
                read(1.0 / wavelength, (-shift - 37.0, shift + 53.0)) * depth,
            )
        };
        let link = bend(spacing * LINK_BEND.0, spacing * LINK_BEND.1, 1_301.0);
        let meander = bend(MEANDER.0, MEANDER.1, 2_719.0);
        (link.0 + meander.0, link.1 + meander.1)
    }

    /// The planet column whose bent place is `(x, z)`: the bend undone, by
    /// asking the bend where it was a few times over. For the mouths, which
    /// are laid on the bent line and judged on the real ground.
    /// In the lattice's frame, both ways.
    pub(super) fn trunk_unbend(&self, spacing: f64, x: f64, z: f64) -> (f64, f64) {
        let (mut px, mut pz) = (x, z);
        for _ in 0..10 {
            let (bx, bz) = self.trunk_bend(spacing, px, pz);
            (px, pz) = (x - bx / self.trunk_squash(pz), z - bz);
        }
        (px, pz)
    }

    /// `trunk_reach` at a point of the lattice's frame, `squash` its row's
    /// (`trunk_squash`). Everything past the cull is measured in a chart of
    /// the ground round the column: the frame's x times `squash`, so a
    /// distance, a width and the way to the water (`Reach::toward`) are
    /// blocks of the column's own row -- the walked grid's -- and
    /// `trunk_mouth` steps by them as they are.
    fn trunk_reach_exact(&self, x: f64, z: f64, squash: f64) -> Option<Reach> {
        self.lap()?;
        let drainage = self.drainage();
        let spacing = drainage.spacing;
        let s = squash;
        // A cheap first look, unbent: no drawn link anywhere near.
        let (ci, ck) = (
            (x / spacing).floor() as i32,
            ((z - drainage.south) / spacing).floor() as i32,
        );
        if !drainage.at(ci, ck).is_some_and(|(node, _)| node.near) {
            return None;
        }
        let (bx, bz) = self.trunk_bend(spacing, x, z);
        let p = (x + bx / s, z + bz);
        let (ci, ck) = (
            (p.0 / spacing).floor() as i32,
            ((p.1 - drainage.south) / spacing).floor() as i32,
        );
        let p = (p.0 * s, p.1);
        let mut best: Option<(f64, Reach)> = None;
        let mut carve = f64::INFINITY;
        let look = drainage.look + 1;
        let look_x = widen(look, s, drainage.columns);
        for dk in -look..=look {
            for di in -look_x..=look_x {
                let (ni, nk) = (ci + di, ck + dk);
                let Some((node, shift)) = drainage.at(ni, nk) else {
                    continue;
                };
                if !node.drawn {
                    continue;
                }
                let (lx, lz) = AROUND[node.down as usize];
                let Some((down, down_shift)) = drainage.at(ni + lx, nk + lz) else {
                    continue;
                };
                let here = ((node.x + shift) * s, node.z);
                let there = ((down.x + down_shift) * s, down.z);
                let into = mid(here, there);
                let s_here = drainage.share(node.area);
                let below = if down.drawn || down.down == NO_LINK { down.area } else { node.area };
                let s_down = drainage.share(below);
                let s_into = lerp(s_here, s_down, 0.5);
                let g_into = lerp(node.ground, down.ground, 0.5);
                // **A great river comes in from the networks, it does not
                // start at its full width**: a node no drawn link falls into
                // has its own first half link, fading in.
                let fed = AROUND.iter().any(|&(dx, dz)| {
                    drainage.at(ni + dx, nk + dz).is_some_and(|(up, _)| {
                        up.drawn && AROUND[up.down as usize] == (-dx, -dz)
                    })
                });
                let mut pieces: [Option<Span>; 2] = [None, None];
                if !fed {
                    pieces[0] = Some(Span { piece: Piece::straight(here, into), share: (s_here, s_into), ground: (node.ground, g_into), spring: true });
                }
                let round = down.drawn
                    && drainage.at(ni + lx + AROUND[down.down as usize].0, nk + lz + AROUND[down.down as usize].1).is_some();
                pieces[1] = Some(if round {
                    let (mx, mz) = AROUND[down.down as usize];
                    let (after, after_shift) = drainage.at(ni + lx + mx, nk + lz + mz).expect("a node below");
                    let out = mid(there, ((after.x + after_shift) * s, after.z));
                    let s_after = drainage.share(if after.drawn || after.down == NO_LINK { after.area } else { down.area });
                    let s_out = lerp(s_down, s_after, 0.5);
                    let g_out = lerp(down.ground, after.ground, 0.5);
                    Span { piece: Piece::round(into, there, out), share: (s_into, s_out), ground: (g_into, g_out), spring: false }
                } else {
                    Span { piece: Piece::straight(into, there), share: (s_into, s_down), ground: (g_into, down.ground), spring: false }
                });
                let mouth = drainage.mouths.get(usize::from(node.mouth)).filter(|m| m.kind == MouthKind::Estuary);
                for Span { piece, share: (s0, s1), ground: (g0, g1), spring } in pieces.into_iter().flatten() {
                    if (p.0 - piece.c.0).hypot(p.1 - piece.c.1) - piece.radius() > GREAT.valley {
                        continue;
                    }
                    let near = piece.nearest(p);
                    let share = lerp(s0, s1, near.s);
                    let order = RiverOrder::trunk_between(share);
                    if near.distance > order.valley {
                        continue;
                    }
                    // The funnel of an estuary, widest at its apex and
                    // narrowing upstream over `FUNNEL_LENGTH`.
                    let funnel = mouth.map_or(1.0, |m| {
                        let dx = near.point.0 / s - m.apex.0;
                        let dx = ((dx + drainage.lap / 2.0).rem_euclid(drainage.lap) - drainage.lap / 2.0) * s;
                        let away = dx.hypot(near.point.1 - m.apex.1);
                        1.0 + (FUNNEL_WIDEST - 1.0) * (-away / FUNNEL_LENGTH).exp()
                    });
                    let ground = lerp(g0, g1, near.s);
                    let fade = smoothstep(
                        f64::from(SEA_LEVEL) + order.fades.0,
                        f64::from(SEA_LEVEL) + order.fades.1,
                        ground,
                    );
                    let wet = if spring { fade * smoothstep(0.0, 1.0, near.s) } else { fade };
                    let half = order.half_width * funnel;
                    let valley = Valley::of(half, share, ground, wet);
                    carve = carve.min(reached(valley.height_at(near.distance), near.distance, order.valley));
                    let rank = near.distance / half;
                    if best.is_some_and(|(known, _)| known <= rank) {
                        continue;
                    }
                    let (ex, ez) = near.along;
                    let side = if ex * (p.1 - near.point.1) - ez * (p.0 - near.point.0) >= 0.0 { 1.0 } else { -1.0 };
                    let fall = ((g0 - g1) / piece.length().max(1.0)).max(0.0);
                    best = Some((
                        rank,
                        Reach {
                            distance: near.distance,
                            side,
                            share,
                            fade: wet,
                            along: near.along,
                            fall,
                            toward: (near.point.0 - p.0, near.point.1 - p.1),
                            carve: f64::INFINITY,
                            floor: valley.floor,
                            funnel,
                        },
                    ));
                }
            }
        }
        best.map(|(_, reach)| Reach { carve, ..reach })
    }

    /// **A delta at a planet column**, if one is built out here
    /// (`MouthKind::Delta`): the low wet land of its fan, and how much of a
    /// distributary channel is cut into it. `None` nearly everywhere: a cell
    /// with no delta near says so in one look.
    pub(super) fn delta_at(&self, gx: i32, gz: i32) -> Option<DeltaColumn> {
        self.lap()?;
        let drainage = self.drainage();
        let spacing = drainage.spacing;
        let gx = if self.globe() { gx } else { self.wrap_x(gx) };
        let (x, z) = (self.trunk_frame(gx, gz), f64::from(gz));
        let s = self.trunk_squash(z);
        let (ci, ck) = ((x / spacing).floor() as i32, ((z - drainage.south) / spacing).floor() as i32);
        let (cell, _) = drainage.at(ci, ck)?;
        let mouth = drainage.mouths.get(usize::from(cell.delta))?;
        // In the great rivers' own bent frame, so the main distributary is
        // the great river's own line out to the sea.
        let (bx, bz) = self.trunk_bend(spacing, x, z);
        let (px, pz) = (x + bx / s, z + bz);
        let dx = ((px - mouth.apex.0 + drainage.lap / 2.0).rem_euclid(drainage.lap) - drainage.lap / 2.0) * s;
        let dz = pz - mouth.apex.1;
        let r = dx.hypot(dz);
        let reach = mouth.reach;
        if r > reach * 1.8 {
            return None;
        }
        // The angle off the river's way out, signed.
        let (ux, uz) = mouth.along;
        let angle = (ux * dz - uz * dx).atan2(ux * dx + uz * dz);
        Some(delta_column(mouth, r, angle, |a, b| {
            self.lap().map_or(0.0, |lap| lap.noise2(&self.detail_noise, px, pz, 1.0 / a, (b, -b)))
        }))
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
                out.push(((node.x, node.z), (down.x + shift, down.z), f64::from(node.area) * km2 / f64::from(drainage.unit)));
            }
        }
        out
    }

    /// **The planet's great rivers made now**, if they are not yet: for a
    /// server laying a new world, so the making's screen can say "rivers"
    /// while they are made and not "a place to wake" (`making`), which is
    /// the search that would otherwise ask for them first. Nothing on a
    /// world that has none.
    pub fn lay_rivers(&self) {
        if self.lap().is_some() {
            let _ = self.drainage();
        }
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

    /// The planet's deltas and estuaries, and its lattice's spacing, for the
    /// tests and the maps.
    #[cfg(test)]
    pub(super) fn trunk_mouths(&self) -> (Vec<Mouth>, f64) {
        let drainage = self.drainage();
        (drainage.mouths.clone(), drainage.spacing)
    }

    /// A planet's great-river lattice built from nothing, for the tests that
    /// hold two builds against each other.
    #[cfg(test)]
    pub(super) fn drainage_fresh(&self) -> Drainage {
        self.build_drainage()
    }

    /// **The external way in**: a planet column's x in the lattice's frame
    /// (see "On a globe"). The column itself, taken round the lap, on a
    /// cylinder; on a globe its longitude (`longitude_lap`) in blocks of the
    /// equator. Called once per question, by `trunk_reach` and `delta_at`.
    pub(super) fn trunk_frame(&self, gx: i32, gz: i32) -> f64 {
        match self.lap() {
            Some(lap) if self.globe() => self.longitude_lap(f64::from(gx), gz) * f64::from(lap.circumference()),
            _ => f64::from(self.wrap_x(gx)),
        }
    }

    /// **The internal way out**: the planet column at a point of the
    /// lattice's frame, for reading the country there. Rounded and taken
    /// round the lap on a cylinder, as the lattice always read it; on a
    /// globe the column of the point's own row at its longitude
    /// (`column_of_longitude`), the copy nearest the landing meridian.
    pub(super) fn trunk_column(&self, x: f64, z: f64) -> i32 {
        let circumference = self.circumference().unwrap_or(1);
        if self.globe() {
            let longitude = x / f64::from(circumference);
            return self.column_of_longitude(longitude.rem_euclid(1.0), z.round() as i32).round() as i32;
        }
        (x.round() as i64).rem_euclid(i64::from(circumference)) as i32
    }

    /// How much of the equator's length a planet row's parallel is: the
    /// east-west blocks of the ground in a block of the lattice's frame.
    /// Exactly one on a cylinder, so every product and quotient by it there
    /// is the number it multiplies.
    pub(super) fn trunk_squash(&self, z: f64) -> f64 {
        match self.lap() {
            Some(lap) if self.globe() => self.parallel_of(z.round() as i32) / f64::from(lap.circumference()),
            _ => 1.0,
        }
    }
}

/// What a great river does where it meets the sea. See `Mouth`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MouthKind {
    /// It runs in at its own width.
    Plain,
    /// It has built its coast out into the sea: a fan of low wet land with
    /// its water spread over several channels.
    Delta,
    /// The sea has come up it: a funnel of tidal water opening to the coast.
    Estuary,
}

/// **Where a great river meets the sea, and what it makes there.**
///
/// A delta is a river laying down more silt than the sea takes away, and
/// both halves of that are measured here, as Galloway's triangle sorts the
/// Earth's mouths (`judge_mouth`):
///
/// * **What the river brings** (`supply`): the size of its basin, how high
///   the basin stands and how much of its rain runs off -- the Ganges off
///   the Himalaya under the monsoon, against a river of the same length
///   across a dry plain.
/// * **What the waves take** (`wave`): the open water the coast faces, more
///   where the prevailing wind blows in off it and in the storm belts. The
///   Sao Francisco's cusp, the Senegal's spit.
/// * **What the tide takes** (`tide`): open to an ocean (an inland sea has
///   next to none), raised in a funnel-shaped bay and over a broad shelf,
///   and rolled for where the tide wheels round an amphidromic point and
///   hardly rises. The Thames, the Elbe, the Severn, the Plate.
///
/// So: plenty of silt, and the sea weak on both counts -- a delta, a bird's
/// foot where the water is still (the Mississippi), lobate where the waves
/// round its front (the Nile, the Danube), a cusp where they all but win
/// (the Tiber). A strong tide -- an estuary funnel. Strong waves and little
/// silt -- the river runs in at its own width through a straightened coast.
/// A great river's mouth on an active margin or a steep coast is never a
/// delta: the trench and the deep water carry the silt off (`ACTIVE`,
/// `LOW_COAST`).
///
/// Rejected: **the tide as a roll of the mouth alone** (sixty in a hundred
/// calm), which is what this was. It made two deltas in sixty-three mouths
/// on two planets and none of them for a reason a player could read off
/// the map -- a delta in an open bight as likely as in a sheltered gulf.
/// The roll survives as the amphidromic share of the tide only.
///
/// Rejected too: **a delta at every great river's mouth.** The fan is the
/// decision a player meets at the coast -- a maze of channels and mud to
/// wade, or a crossing a mile wide -- and a coast of nothing but fans is no
/// decision, and no plate tectonics.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Mouth {
    pub kind: MouthKind,
    /// A delta's shape; what it would have been, for any other mouth.
    pub form: DeltaForm,
    /// Where the river's line crosses the coast, in the great rivers' bent
    /// frame (`trunk_bend`), x in the lattice's own copy of the lap.
    pub apex: (f64, f64),
    /// The river's way out to sea, unit length.
    pub along: (f64, f64),
    /// How far a delta's fan reaches out, in blocks.
    pub reach: f64,
    /// The great river's half width at its mouth.
    pub half_width: f64,
    /// A delta's distributaries: the angle each leaves the river's way out
    /// at, and how far out it runs, the main one first.
    pub rays: Vec<(f64, f64)>,
    /// What it was judged on: how far from a brook to a great river the
    /// river is, how much of an active margin the coast is in, and the
    /// broad country of its last node of land and of the sea beyond, over
    /// the sea's level.
    pub flow: f64,
    pub arc: f64,
    pub coast: f64,
    pub shelf: f64,
    /// What the river brings and what the waves and the tide take, each
    /// 0 .. 1. See the type's note.
    pub supply: f64,
    pub wave: f64,
    pub tide: f64,
}

/// **The shape a delta takes**, by how hard the waves work its front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeltaForm {
    /// Still water: long fingers of levee out into the sea along every
    /// channel, the sea between them -- the Mississippi's.
    BirdsFoot,
    /// Some waves: the front rounded into a lobe between its channels --
    /// the Nile's, the Danube's, the Volga's.
    Lobate,
    /// Waves all but winning: one channel, its mouth a blunt point with
    /// the beaches swept straight either side -- the Tiber's, the Ebro's.
    Cuspate,
}

impl DeltaForm {
    /// How far its front reaches, against a lobate fan's.
    fn reach(self) -> f64 {
        match self {
            DeltaForm::BirdsFoot => 1.15,
            DeltaForm::Lobate => 1.0,
            DeltaForm::Cuspate => 0.7,
        }
    }

    /// How many channels it is laid with, from a roll of the mouth: the
    /// main one always among them. A cusp has a second only because a fan
    /// of one channel is a river mouth, not a delta (`great_mouths`).
    fn channels(self, roll: u32) -> usize {
        match self {
            DeltaForm::BirdsFoot => 4 + (roll % 2) as usize,
            DeltaForm::Lobate => 3 + (roll % 2) as usize,
            DeltaForm::Cuspate => 2,
        }
    }

    /// How wide a lobe stands round each channel, in radians, and how far
    /// out the front stands between channels, as a share of the reach.
    fn lobe(self) -> (f64, f64) {
        match self {
            DeltaForm::BirdsFoot => (0.16, 0.35),
            DeltaForm::Lobate => (0.4, 0.7),
            DeltaForm::Cuspate => (0.55, 0.5),
        }
    }
}

/// What a great river's mouth is judged on (`judge_mouth`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Shore {
    /// How far from a brook to a great river it is, 0 .. 1.
    pub flow: f64,
    /// How much of an active margin its coast is in.
    pub arc: f64,
    /// Whether its last node of land is under `LOW_COAST`.
    pub low: bool,
    pub supply: f64,
    pub wave: f64,
    pub tide: f64,
}

/// What `judge_mouth` makes of a mouth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Judged {
    pub kind: MouthKind,
    pub form: DeltaForm,
}

/// **A mouth's kind and a delta's shape from the river and the sea**: see
/// `Mouth`. A delta where the silt outweighs the waves and the tide together
/// and the tide is under `TIDE_SCOURS`; a plain mouth where the waves win
/// over a river that builds nothing; an estuary otherwise -- where the tide
/// wins, or the coast is too steep or too active to build on.
pub(super) fn judge_mouth(shore: Shore) -> Judged {
    let Shore { flow, arc, low, supply, wave, tide } = shore;
    let form = if wave < BIRDS_FOOT_WAVES {
        DeltaForm::BirdsFoot
    } else if wave < CUSP_WAVES {
        DeltaForm::Lobate
    } else {
        DeltaForm::Cuspate
    };
    let kind = if flow < ESTUARY_SHARE {
        MouthKind::Plain
    } else if flow >= DELTA_SHARE && arc < ACTIVE && low && tide < TIDE_SCOURS && supply > SEA_TAKES * (wave + tide) {
        MouthKind::Delta
    } else if wave > STRAIGHT_WAVES && wave > tide && arc < ACTIVE {
        MouthKind::Plain
    } else {
        MouthKind::Estuary
    };
    Judged { kind, form }
}

/// How much of the river's silt the sea's wave and tide each take, against
/// its supply: a delta stands where `supply > SEA_TAKES * (wave + tide)`.
const SEA_TAKES: f64 = 0.35;
/// The tide over which nothing is built: the ebb scours every bar.
const TIDE_SCOURS: f64 = 0.55;
/// The waves under which a delta is a bird's foot, and over which a cusp.
const BIRDS_FOOT_WAVES: f64 = 0.22;
const CUSP_WAVES: f64 = 0.5;
/// The waves over which a great river's mouth that builds nothing is a
/// straight coast and not an estuary: the swell drives a bar across it.
const STRAIGHT_WAVES: f64 = 0.45;
/// The shares of its full reach a delta's fan is tried at, longest first:
/// see `great_mouths`, "A bay's head".
const BAY_HEAD: [f64; 7] = [1.0, 0.7, 0.5, 0.35, 0.25, 0.18, 0.12];
/// How far to either hand a bay's width is read, in links.
const BAY_SIDE: i32 = 6;
/// How far out along a heading the fetch is read, in links of the lattice.
const FETCH: i32 = 10;
/// How much of the planet's lattice open sea has to reach for its tide to
/// be an ocean's: about the Mediterranean's share of the Earth five times.
const OCEAN_SHARE: f64 = 1.0 / 40.0;

/// How much of the rain that falls runs off to the river, 0 .. 1, for the
/// humidity -1 (arid) .. +1 (rainforest): next to none in a desert, and
/// more than in proportion where it is wet, as the Earth's runoff is.
fn runoff(humidity: f64) -> f64 {
    let wet = ((humidity + 1.0) / 2.0).clamp(0.0, 1.0);
    wet * wet.sqrt()
}

/// How far from a brook's to a great river's a river has to be to build a
/// delta, and to have an estuary.
const DELTA_SHARE: f64 = 0.45;
const ESTUARY_SHARE: f64 = 0.25;
/// The highest a coast's last node of land stands over the sea for a delta
/// to build out from it.
///
/// **No test of the shelf**, though a delta wants a shallow one: this
/// planet's coast spline is steep by design (`scale`, the coast's module
/// note), and the sea a link off every coast of the small planet lies
/// thirty-six to forty-six blocks down -- a shelf test kept not one delta
/// of sixty-three great mouths. The fan is raised over the deep water as a
/// steep front instead, which is what a delta building into a deep basin
/// has (the Fraser's).
const LOW_COAST: f64 = 30.0;
// How much of an active margin (`plates::Continents::arc`) a coast is in
/// at which a delta is no longer built: the trench carries the silt away.
const ACTIVE: f64 = 0.3;
/// A delta's fan's reach at the delta share and at the widest river.
const FAN: (f64, f64) = (900.0, 2_000.0);
/// How many times its width an estuary is at its apex, and over how many
/// blocks upstream the funnel closes to the river's own width (by e).
pub(super) const FUNNEL_WIDEST: f64 = 4.5;
pub(super) const FUNNEL_LENGTH: f64 = 900.0;
/// The bed of a distributary under the sea's level.
const DISTRIBUTARY_DEPTH: f64 = 3.0;

/// A delta at one column: see `WorldGen::delta_at`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DeltaColumn {
    /// The height the fan raises the sea floor to; the land is never
    /// lowered by it.
    pub land: f64,
    /// How much of a distributary channel is cut here, 0 .. 1, and to what.
    pub channel: f64,
    pub bed: f64,
    /// How much of the fan's dry land this is, 0 .. 1: a river's country and
    /// not the sea's shore, for the biome, the banks and the cliffs.
    pub inside: f64,
}

/// A delta's fan and channels at `r` from its apex and `angle` off its way
/// out. `noise(wavelength, shift)` is a field -1 .. 1 at the column.
///
/// **The fan is lobed at its channels**: a delta builds out where its
/// water carries the silt, so the coast stands furthest out at the mouths
/// of its distributaries and falls back between them -- the bird's foot of
/// the Mississippi, the lobes of the Danube. A round fan read as a dish set
/// on the sea.
pub(super) fn delta_column(mouth: &Mouth, r: f64, angle: f64, noise: impl Fn(f64, f64) -> f64) -> DeltaColumn {
    let reach = mouth.reach;
    let sea = f64::from(SEA_LEVEL);
    let (spread, between) = mouth.form.lobe();
    let mut lobe: f64 = 0.0;
    let mut channel: f64 = 0.0;
    for (k, &(start, length)) in mouth.rays.iter().enumerate() {
        // Each channel leaves the apex along the river and turns out to its
        // own angle over the first half of the fan, wandering as it goes;
        // the main one stays on the river's own line.
        let wander = if k == 0 { 0.0 } else { 0.12 * noise(reach * 0.45, 91.0 * k as f64) * smoothstep(0.0, 0.3 * reach, r) };
        let heading = start * smoothstep(0.0, 0.6 * reach, r) + wander;
        let off = angle - heading;
        let narrows = 1.0 - 0.35 * (r / reach).min(1.0);
        let half = (mouth.half_width * if k == 0 { 0.55 } else { 0.38 } * narrows).max(4.0);
        // **A finger is wider than its channel**: its levees stand either
        // side of the water. A lobe of a fixed angle was narrower than the
        // channel it carries on a bay-head fan of a few hundred blocks, and
        // the bird's foot there was its channels alone, cut in the open sea.
        let spread = spread.max(2.5 * half / r.max(1.0));
        lobe = lobe.max((-(off / spread).powi(2)).exp() * smoothstep(1.2 * length, 0.8 * length, r).max(0.4));
        if r > length {
            continue;
        }
        let across = 2.0 * r * (off.abs().min(std::f64::consts::PI) / 2.0).sin();
        channel = channel.max(1.0 - smoothstep(0.55 * half, half, across));
    }
    let rim = reach * (between + (1.0 - between) * lobe + 0.1 * noise(reach * 0.3, 17.0));
    // Seaward of the coast only, but all round the apex near it: an apex a
    // little off the coast still joins the land.
    let side = smoothstep(1.45, 1.1, angle.abs()).max(1.0 - smoothstep(0.3 * reach, 0.45 * reach, r));
    let out = smoothstep(0.85 * rim, 1.1 * rim, r);
    // Low wet land a block or so over the water, with hollows of a block
    // under it: the silt laid unevenly, sloughs and levees.
    let flat = sea + 0.75 + 0.6 * noise(55.0, 3.0);
    // ...and past the rim the delta's front falls away to the sea floor
    // well under any shelf it stands on, inside the reach the cells are
    // marked to: a fan that stopped at a shallow depth stood a disc of
    // shoal round every delta with its edge ruled on the sea.
    let fan = flat - 9.0 * out - 80.0 * smoothstep(1.1 * rim, 1.6 * rim, r);
    DeltaColumn {
        land: sea - 90.0 + (fan - (sea - 90.0)) * side,
        channel: channel * side,
        bed: sea - DISTRIBUTARY_DEPTH,
        inside: (1.0 - smoothstep(0.85 * rim, rim, r)) * side,
    }
}

/// `cells` of the equator's lattice, as cells of a row whose parallel is
/// `squash` of the equator: as many more as the row is narrower, and never
/// more than half the row round. `cells` itself on a cylinder.
fn widen(cells: i32, squash: f64, columns: i32) -> i32 {
    if squash >= 1.0 {
        cells
    } else {
        ((f64::from(cells) / squash).ceil() as i32).min(columns / 2 + 1)
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
