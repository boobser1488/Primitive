//! Rivers as a drainage network: brooks that join into rivers, rivers that
//! widen below every confluence, and every channel running down to the sea or
//! to a great river that does. What the `Catchments` edition of a planet draws
//! (`Edition`); every older world keeps the courses of `landforms`.
//!
//! ## What was asked
//!
//! "Возьми только хорошее от TFC." TerraFirmaCraft's rivers are a graph: they
//! start at the shore and grow inland a step at a time, several sources drain
//! into one vertex so a river branches, the width grows by a step per edge
//! downstream, and every river reaches the sea. Ours were the open zero lines
//! of a wave field (`landforms::drained_field`): each one crossed the
//! continent from coast to coast and never met another, a brook ran only
//! *near* the river it was meant to feed (`tributary_reach`), and a river was
//! one width from the hills to the sea. A player following a brook downstream
//! never stood at the place where it falls into something bigger, because
//! there was no such place.
//!
//! ## What is drawn
//!
//! A lattice of nodes, one a pond cell (`NODE`, `scale::EARTH_POND_CELL`),
//! each jittered inside its cell so the lattice never shows. Each node has a
//! height -- the broad country there, with the great river already cut into
//! it (`drainage_ground`) -- and **drains to the neighbour of its eight it
//! falls to most steeply**. That is the whole graph: a node's link is a
//! question about nine nodes, so it is the same answer whichever region asked
//! it, and a chunk still needs nothing from any other chunk.
//!
//! * **An outlet** is a node at or under the sea's level: in the sea, or in a
//!   great river's channel (which is cut under it). A channel is drawn only
//!   from a node whose links reach an outlet in at most `REACH` steps, so
//!   **every channel drawn runs, edge by edge, to the sea or to a great river
//!   that does** -- and a node whose links end in a hollow of the broad
//!   country with no way out is dry ground. That is an endorheic basin, which
//!   is steppe, and the lakes there are the proved basins of `lake_site`.
//! * **How much country drains through a node** is counted (`acc`), capped at
//!   `REACH`, and a channel starts where it reaches `SPRING`. The count only
//!   grows downstream, and grows by the whole of a tributary at a confluence,
//!   so **the channel's width -- from a brook's to a river's -- never narrows
//!   downstream and steps up below every confluence** (`share`).
//! * **The channel fades in by the same broad height** its links fall by
//!   (`fade`), read along the edge between its two nodes. Downstream that
//!   height only falls, so once a channel is there it stays there to the
//!   outlet: no reach of standing water closed at both ends, which is what
//!   `probe_river_ends` found half the Earth scale's brooks were.
//!
//! ## Why a count capped at `REACH` can be known from a region
//!
//! The uncapped count is a question about a whole basin, and a basin is a
//! continent wide. Capped, it is not: if every node upstream of a node is
//! within `REACH` links of it, they are all within `REACH` nodes of it on
//! the lattice, and a window that wide sees all of them; and if any is
//! further, the chain of links from it passes through `REACH` nodes inside
//! the window, and the count is past the cap anyway. So a region is computed
//! over its own nodes and a margin of `REACH` more on every side, and every
//! node it keeps has exactly the number any other region would have given it.
//! The same holds for the steps to an outlet. A region is remembered per
//! thread (`REGIONS`), as TFC remembers its region cells, and is about
//! twenty thousand nodes of broad country -- read once for sixty-four square
//! kilometres of chunks.
//!
//! ## Rejected
//!
//! * **TFC's own growth, from the shore inland.** It grows each river by a
//!   random walk away from the sea, which is a question about the whole
//!   region it grows in and about the order the rivers were grown in -- a
//!   river that had already taken a cell keeps the next one out. TFC can,
//!   because a TFC region is the unit of all its generation; a chunk here is
//!   made from the seed and its own columns (`generate_chunk`), and a river
//!   that depended on which neighbour was grown first would come apart at a
//!   region seam. Steepest descent gives the same three things -- sources
//!   that join, width by edges, every river at the sea -- from a rule that is
//!   one node's.
//! * **Keeping the wave and adding confluences to it.** A wave's lines are
//!   parallel by construction (that is what keeps them open), and two
//!   parallel lines never meet; the brooks ran *across* their river to look
//!   as though they met it. The great river keeps its wave: it is twenty
//!   kilometres from its neighbour, it crosses continents, and it is the
//!   trunk every network here drains into.
//! * **Descent on the real ground**, downs, grain and all. A down is thirty
//!   blocks over a fold four hundred metres away, and at the node spacing
//!   every hollow between two of them is a pit: the networks broke into
//!   pieces a few nodes long, each ending in a hollow. The broad country is
//!   what water finds its way across over the time a valley takes to form;
//!   the downs are what it cuts through on the way, and the valley does.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock};

use super::banks::{RiverBank, RiverCut};
use super::scale::RiverOrder;
use super::{hash2, smoothstep, TileStore, WorldGen, WorldKey, SEA_LEVEL};

/// The spacing of the drainage lattice, in blocks: one node a pond cell, so a
/// pond's cell and a node's are one cell and a spring's pond is found by its
/// cell (`spring_in_cell`). It divides every lap (`planet::LAP_UNIT`), so the
/// lattice closes round a planet.
pub(super) const NODE: i32 = super::scale::EARTH_POND_CELL;

/// How far a node is moved about its cell, as a share of the cell either way.
/// Under a half, so two nodes never swap places and the eight neighbours of a
/// node are always the eight around it.
const JITTER: f64 = 0.36;

/// The cap on how much country a node counts as draining through it, and on
/// how many links to an outlet a channel may be drawn from: about five
/// kilometres of river, and a river's full width at forty nodes of country,
/// two thirds of a square kilometre.
///
/// **Forty, and the cost is the square of it**: the margin a region is
/// computed over is this wide on every side. At sixty the margin was most of
/// the work and the rivers were no longer -- they are already five
/// kilometres long where the lowland is that wide, and the lowland is the
/// low *half* of the land (`RiverOrder::fades`).
pub(super) const REACH: i32 = 40;

/// How much country -- nodes of it -- a channel needs before it is drawn:
/// the spring. Under it the water is in the ground and the rain on it.
pub(super) const SPRING: u16 = 6;

/// A region's own nodes a side, and the ring of neighbours it keeps beyond
/// them so a column at its edge reads every edge near it from one region.
const CORE: i32 = 64;
const HALO: i32 = 5;
/// How far round a column's own node a column looks for an edge: the widest
/// valley (`RIVER.valley`) and a whole link.
const LOOK: i32 = 4;
const _: () = assert!(LOOK < HALO, "a column looks past what its region keeps");
/// The margin a region is computed over: the cap, the ring it keeps, and one
/// more whose own links are not known (its neighbours are outside).
const MARGIN: i32 = REACH + HALO + 2;
const SIDE: i32 = CORE + 2 * MARGIN;
const KEPT: i32 = CORE + 2 * (HALO + 1);

/// How many regions the process remembers: a region is eight kilometres a
/// side and a quarter of a megabyte kept, and a server's players are seldom
/// in more than a few -- but a region is seconds to build again, so the store
/// is sized for a small planet's whole temperate belt (twenty-four), which the
/// tests walk, and not for the few a player stands in.
const REGIONS_KEPT: usize = 32;

/// A node at or under this height over the sea's level is an outlet.
const OUTLET: f64 = 0.5;

/// The links' "none".
const NO_LINK: u8 = u8::MAX;
const NEVER: u8 = u8::MAX;

/// The eight directions, round from east.
const AROUND: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// The catchment river at its two ends: a brook at a spring, a river at the
/// cap. Every number between is a share of the way from one to the other
/// (`RIVER.between`), so the width a column reads is the width of the count
/// of country above it.
///
/// **The brook and the river are the Earth's** (`scale::EARTH_RIVERS`), whose
/// widths were measured against real ones; what is new is that one channel is
/// both, a brook in its first kilometre and a river by its last.
pub(super) const BROOK: RiverOrder = super::scale::EARTH_RIVERS[2];
pub(super) const RIVER: RiverOrder = super::scale::EARTH_RIVERS[1];

/// The template the world's list carries for the network: the river's
/// numbers (the widest the network gets, which every cull reads), marked as a
/// catchment so `WorldGen::river` reads the graph and not a field.
pub(super) const CATCHMENT: RiverOrder = RiverOrder {
    catchment: true,
    course: None,
    meander: None,
    ..RIVER
};

/// The catchment's orders: the great river, as the landforms draw it, and the
/// network that drains into it and into the sea.
pub(super) const CATCHMENT_RIVERS: [RiverOrder; 2] =
    [super::landforms::LANDFORM_RIVERS[0], CATCHMENT];

/// How far a channel's line is pushed about, so a link is not a ruler line
/// between two nodes: a wavelength and a reach in blocks. A third of a link
/// wide, which bends a reach without ever taking it out of its valley.
const BEND: (f64, f64) = (210.0, 40.0);

#[derive(Clone, Copy, Debug, Default)]
struct Node {
    /// Where the node is, in planet blocks, unwrapped in the region's frame.
    x: f64,
    z: f64,
    /// The broad country here, the great river cut in (`drainage_ground`).
    ground: f64,
    /// Which of `AROUND` it drains to, or `NO_LINK`.
    down: u8,
    /// Links to an outlet, or `NEVER` past `REACH` or into a pit.
    steps: u8,
    /// Nodes of country draining through it, itself included, capped.
    acc: u16,
}

impl Node {
    fn outlet(&self) -> bool {
        self.ground <= f64::from(SEA_LEVEL) + OUTLET
    }

    /// Whether a channel is drawn from this node down its link.
    fn flows(&self) -> bool {
        self.down != NO_LINK
            && i32::from(self.steps) <= REACH
            && self.acc >= SPRING
            && !self.outlet()
    }
}

/// One region's nodes, with the ring round them. See the module note.
pub(super) struct Region {
    /// The lattice index of the first kept node, unwrapped.
    first: (i32, i32),
    nodes: Vec<Node>,
}

impl Region {
    fn at(&self, ix: i32, iz: i32) -> &Node {
        let (i, k) = (ix - self.first.0, iz - self.first.1);
        debug_assert!(
            (0..KEPT).contains(&i) && (0..KEPT).contains(&k),
            "a node outside its region's ring"
        );
        &self.nodes[(k * KEPT + i) as usize]
    }
}

/// Every region the process has built lately, for every thread. See
/// `catchment_region`.
fn shared_regions() -> &'static Mutex<RegionStore> {
    static REGIONS: OnceLock<Mutex<RegionStore>> = OnceLock::new();
    REGIONS.get_or_init(|| Mutex::new(TileStore::new(REGIONS_KEPT)))
}

/// A region's slot in the shared store: filled once, by whoever asks first.
type RegionSlot = Arc<OnceLock<Arc<Region>>>;
type RegionStore = TileStore<RegionSlot>;
/// A world and a region or a column of it.
type Place = (WorldKey, i32, i32);

thread_local! {
    /// The last region this thread read.
    static LAST_REGION: RefCell<Option<(Place, Arc<Region>)>> = const { RefCell::new(None) };
    /// The last column asked, and its answer: one column asks four or five
    /// times (the cut, the current, the coast, the lake, the margin).
    static LAST: std::cell::Cell<Option<(Place, Option<Reach>)>> = const { std::cell::Cell::new(None) };
}

/// Where a column stands to the nearest channel of the network.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reach {
    /// From the channel's middle line, in blocks.
    pub distance: f64,
    /// Which side of the line, by the link's own direction: the sign a
    /// field's would have been, for the banks.
    pub side: f64,
    /// How far from a brook to a river the channel is here, 0 .. 1.
    pub share: f64,
    /// How much of a channel the broad country lets there be here, 0 .. 1,
    /// and the spring's own fade in.
    pub fade: f64,
    /// Which way the water runs, unit length.
    pub along: (f64, f64),
    /// How far the broad country falls along the link, per block.
    pub fall: f64,
}

/// How far from a brook to a river a node's count of country is, 0 .. 1: the
/// square root, so a brook widens fastest over its first confluences, where a
/// tributary is the most of what it carries.
pub(super) fn share(acc: u16) -> f64 {
    let span = f64::from(REACH as u16 - SPRING);
    ((f64::from(acc.min(REACH as u16)) - f64::from(SPRING)) / span)
        .clamp(0.0, 1.0)
        .sqrt()
}

/// One number between a brook's and a river's.
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl RiverOrder {
    /// The catchment river `share` of the way from a brook to a river: what a
    /// column of it is cut with. See `BROOK`.
    pub(super) fn between(share: f64) -> RiverOrder {
        let flow = super::currents::Flow {
            calm: lerp(
                f64::from(BROOK.flow.calm),
                f64::from(RIVER.flow.calm),
                share,
            ) as f32,
            rapid: lerp(
                f64::from(BROOK.flow.rapid),
                f64::from(RIVER.flow.rapid),
                share,
            ) as f32,
            reach: lerp(BROOK.flow.reach, RIVER.flow.reach, share),
        };
        RiverOrder {
            half_width: lerp(BROOK.half_width, RIVER.half_width, share),
            valley: lerp(BROOK.valley, RIVER.valley, share),
            depth: lerp(f64::from(BROOK.depth), f64::from(RIVER.depth), share).round() as i32,
            fades: (
                lerp(BROOK.fades.0, RIVER.fades.0, share),
                lerp(BROOK.fades.1, RIVER.fades.1, share),
            ),
            flow,
            // **A brook's valley is a fold, not a wall**: no terrace on it
            // (`cut_order`), which reads `feeds` for exactly that. Nothing
            // else reads it of a catchment.
            feeds: if share < 0.5 { Some(0) } else { None },
            ..CATCHMENT
        }
    }
}

impl WorldGen {
    /// The broad country at a planet column, with the great river cut into
    /// it: what the network's links fall by. The coast's spline, the ranges
    /// and the rolling land -- the terms of `land_before_rivers` a few
    /// kilometres across and wider -- and none of the downs, the hills or
    /// the grain (see the module note's last rejection).
    pub(super) fn drainage_ground(&self, gx: i32, gz: i32) -> f64 {
        let basin = self.basin(gx, gz);
        let continent = self.open_sea(gx, gz, basin);
        let base = self.coast_profile(continent, basin);
        let land = smoothstep(f64::from(SEA_LEVEL) + 1.0, f64::from(SEA_LEVEL) + 7.0, base);
        let highland = self.highland(gx, gz);
        let relief = match self.planet_ranges(gx, gz, highland, land) {
            Some(r) => (r.height + self.belt_uplift(highland) * (1.0 - r.gap)) * land,
            None => {
                let lean = self.unworn_lean(highland);
                let unworn = smoothstep(0.2 + lean, -0.45 + lean, self.erosion(gx, gz));
                self.ridges(gx, gz).powi(2) * self.relief_amplitude(highland) * land * unworn
            }
        };
        let ground = base + relief + self.rolling(gx, gz, highland) * land;
        let great = &CATCHMENT_RIVERS[0];
        let cut = self.river(great, gx, gz, ground);
        self.cut_order(great, gx, gz, ground, &cut)
    }

    /// Where the node of lattice cell `(ix, iz)` stands, unwrapped.
    fn node_position(&self, ix: i32, iz: i32) -> (f64, f64) {
        let roll = hash2(self.wrap_cell(ix, NODE), iz, self.seed.wrapping_add(0xCA7C));
        let jitter = |bits: u32| (f64::from(bits & 0xFFFF) / 65_535.0 * 2.0 - 1.0) * JITTER;
        (
            (f64::from(ix) + 0.5 + jitter(roll)) * f64::from(NODE),
            (f64::from(iz) + 0.5 + jitter(roll >> 16)) * f64::from(NODE),
        )
    }

    /// The region `(rx, rz)` of this world, remembered.
    ///
    /// **Shared by every thread, and built by one.** A region is seconds of
    /// work (`what_one_region_costs`), and the server's chunk workers all
    /// walk into the same one together: kept per thread, as the slow tiles
    /// are, every worker built it again, each waiting seconds for the answer
    /// the one beside it already had. So the store is the process's, a
    /// region is a cell the first thread to ask fills while the others wait
    /// on it (`OnceLock`), and each thread keeps the last region it read so
    /// a column's question takes no lock at all.
    fn catchment_region(&self, rx: i32, rz: i32) -> Arc<Region> {
        let key = (self.key(), rx, rz);
        if let Some(region) = LAST_REGION.with(|last| {
            last.borrow()
                .as_ref()
                .filter(|(at, _)| *at == key)
                .map(|(_, r)| r.clone())
        }) {
            return region;
        }
        let cell = {
            let mut store = shared_regions()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            store
                .get_or_insert(key, || Arc::new(OnceLock::new()))
                .clone()
        };
        // Built outside the lock: the other regions stay readable meanwhile.
        let region = cell
            .get_or_init(|| Arc::new(self.build_region(rx, rz)))
            .clone();
        LAST_REGION.with(|last| *last.borrow_mut() = Some((key, region.clone())));
        region
    }

    /// A region's nodes, worked out over its margin. See the module note.
    fn build_region(&self, rx: i32, rz: i32) -> Region {
        let circumference = self.circumference().unwrap_or(i32::MAX);
        let (x0, z0) = (rx * CORE - MARGIN, rz * CORE - MARGIN);
        let side = SIDE as usize;
        let mut nodes = vec![Node::default(); side * side];
        for k in 0..SIDE {
            for i in 0..SIDE {
                let (x, z) = self.node_position(x0 + i, z0 + k);
                let gx = (x.round() as i64).rem_euclid(i64::from(circumference)) as i32;
                // **The slow fields read exactly at the node**, not blended
                // off their tiles: a region's window is twenty kilometres a
                // side, eighty tiles to a row of nodes against the sixty-four
                // a thread keeps, so a row walked through the tiles built
                // every tile again for every node -- twenty-five lattice
                // points of the plates for one -- and one region took
                // minutes. Exactly, it is one point a node.
                let gz = z.round() as i32;
                let ground =
                    self.with_exact_slow_forgotten(gx, gz, || self.drainage_ground(gx, gz));
                nodes[(k * SIDE + i) as usize] = Node {
                    x,
                    z,
                    ground,
                    down: NO_LINK,
                    steps: NEVER,
                    acc: 0,
                };
            }
        }
        // The links: steepest descent among the eight, the outer ring left
        // unlinked (its neighbours are not here).
        for k in 1..SIDE - 1 {
            for i in 1..SIDE - 1 {
                let here = nodes[(k * SIDE + i) as usize];
                if here.outlet() {
                    continue;
                }
                let mut best = (0.0, NO_LINK);
                for (d, (dx, dz)) in AROUND.iter().enumerate() {
                    let there = nodes[((k + dz) * SIDE + i + dx) as usize];
                    let fall =
                        (here.ground - there.ground) / (there.x - here.x).hypot(there.z - here.z);
                    if fall > best.0 {
                        best = (fall, d as u8);
                    }
                }
                nodes[(k * SIDE + i) as usize].down = best.1;
            }
        }
        let below = |index: usize, node: &Node| -> Option<usize> {
            (node.down != NO_LINK).then(|| {
                let (dx, dz) = AROUND[node.down as usize];
                (index as i32 + dz * SIDE + dx) as usize
            })
        };
        // Lowest first: a node's link is always lower, so it is settled first.
        let mut order: Vec<usize> = (0..nodes.len()).collect();
        order.sort_by(|&a, &b| nodes[a].ground.total_cmp(&nodes[b].ground).then(a.cmp(&b)));
        for &index in &order {
            let node = nodes[index];
            nodes[index].steps = if node.outlet() {
                0
            } else {
                match below(index, &node) {
                    Some(down) if i32::from(nodes[down].steps) < REACH => nodes[down].steps + 1,
                    _ => NEVER,
                }
            };
        }
        // Highest first: everything above a node has given it its count.
        let mut acc = vec![1u32; nodes.len()];
        for &index in order.iter().rev() {
            if let Some(down) = below(index, &nodes[index]) {
                acc[down] += acc[index];
            }
        }
        for (node, count) in nodes.iter_mut().zip(acc) {
            node.acc = count.min(REACH as u32) as u16;
        }
        let skip = (MARGIN - HALO - 1) as usize;
        let kept = (0..KEPT as usize)
            .flat_map(|k| (0..KEPT as usize).map(move |i| (k, i)))
            .map(|(k, i)| nodes[(k + skip) * side + i + skip])
            .collect();
        Region {
            first: (x0 + skip as i32, z0 + skip as i32),
            nodes: kept,
        }
    }

    /// The region that keeps a lattice cell's node and the ring round it,
    /// and the cell's index in that region's frame.
    fn region_of(&self, ix: i32, iz: i32) -> (Arc<Region>, i32, i32) {
        let wrapped = self.wrap_cell(ix, NODE);
        let (rx, rz) = (wrapped.div_euclid(CORE), iz.div_euclid(CORE));
        (self.catchment_region(rx, rz), wrapped, iz)
    }

    /// Where a planet column stands to the network, or `None` where no
    /// channel's valley could reach it. Remembered for the last column.
    pub(super) fn catchment_reach(&self, gx: i32, gz: i32) -> Option<Reach> {
        let key = (self.key(), self.wrap_x(gx), gz);
        if let Some((at, reach)) = LAST.with(std::cell::Cell::get) {
            if at == key {
                return reach;
            }
        }
        let reach = self.reach_exact(self.wrap_x(gx), gz);
        LAST.with(|last| last.set(Some((key, reach))));
        reach
    }

    fn reach_exact(&self, gx: i32, gz: i32) -> Option<Reach> {
        // The line pushed about by a slow warp, the Earth's meander at a
        // link's size: see `BEND`.
        let (x, z) = (f64::from(gx), f64::from(gz));
        let (wavelength, reach) = BEND;
        let (px, pz) = match self.lap() {
            Some(lap) => (
                x + lap.noise2(&self.warp_noise, x, z, 1.0 / wavelength, (511.0, -511.0)) * reach,
                z + lap.noise2(&self.warp_noise, x, z, 1.0 / wavelength, (-528.0, 528.0)) * reach,
            ),
            None => (x, z),
        };
        let (ix, iz) = (
            (px / f64::from(NODE)).floor() as i32,
            (pz / f64::from(NODE)).floor() as i32,
        );
        let (region, wx, wz) = self.region_of(ix, iz);
        // The column in the region's frame: the same x a lap round, if the
        // node's index was.
        let px = px + f64::from((wx - ix) * NODE);
        let widest = RIVER.valley;
        let mut best: Option<(f64, Reach)> = None;
        for dz in -LOOK..=LOOK {
            for dx in -LOOK..=LOOK {
                let node = region.at(wx + dx, wz + dz);
                if !node.flows() {
                    continue;
                }
                let (lx, lz) = AROUND[node.down as usize];
                let down = region.at(wx + dx + lx, wz + dz + lz);
                let (ax, az, bx, bz) = (node.x, node.z, down.x, down.z);
                let (ex, ez) = (bx - ax, bz - az);
                let length2 = ex * ex + ez * ez;
                let t = (((px - ax) * ex + (pz - az) * ez) / length2).clamp(0.0, 1.0);
                let (qx, qz) = (ax + ex * t, az + ez * t);
                let distance = (px - qx).hypot(pz - qz);
                if distance > widest {
                    continue;
                }
                let share = lerp(share(node.acc), share(down.acc), t);
                let half = lerp(BROOK.half_width, RIVER.half_width, share);
                // The nearest *for its width*: a column between a brook and
                // the river it joins belongs to the river sooner than the
                // blocks say.
                let rank = distance / half;
                if best.is_some_and(|(known, _)| known <= rank) {
                    continue;
                }
                let length = length2.sqrt();
                let along = (ex / length, ez / length);
                let ground = lerp(node.ground, down.ground, t);
                let order = RiverOrder::between(share);
                let fade = smoothstep(
                    f64::from(SEA_LEVEL) + order.fades.0,
                    f64::from(SEA_LEVEL) + order.fades.1,
                    ground,
                );
                // **A spring comes up, it does not start at full width**: the
                // first link of a channel fades in over its first half.
                let spring = if self.springs_here(&region, wx + dx, wz + dz) {
                    smoothstep(0.0, 0.5, t)
                } else {
                    1.0
                };
                let side = if ex * (pz - az) - ez * (px - ax) >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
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
                    },
                ));
            }
        }
        best.map(|(_, reach)| reach)
    }

    /// Whether the node at `(ix, iz)` is where a channel begins: it flows,
    /// and nothing that flows drains into it.
    fn springs_here(&self, region: &Region, ix: i32, iz: i32) -> bool {
        region.at(ix, iz).flows()
            && AROUND.iter().all(|&(dx, dz)| {
                let up = region.at(ix + dx, iz + dz);
                !up.flows() || {
                    let (lx, lz) = AROUND[up.down as usize];
                    (lx, lz) != (-dx, -dz)
                }
            })
    }

    /// The spring in a pond's cell -- which is a node's cell (`NODE`) -- if
    /// there is one whose channel the country lets be seen: where it is, and
    /// which way its water leaves. For the lakes at the heads of rivers
    /// (`lake_candidate`).
    pub(super) fn spring_in_cell(
        &self,
        cell_x: i32,
        cell_z: i32,
    ) -> Option<((f64, f64), (f64, f64))> {
        let (region, wx, wz) = self.region_of(cell_x, cell_z);
        if !self.springs_here(&region, wx, wz) {
            return None;
        }
        let node = region.at(wx, wz);
        // Only where the channel shows: a spring up in country too high for
        // a brook to be cut is water nobody sees come up.
        if node.ground > f64::from(SEA_LEVEL) + BROOK.fades.0 {
            return None;
        }
        let (lx, lz) = AROUND[node.down as usize];
        let down = region.at(wx + lx, wz + lz);
        let length = (down.x - node.x).hypot(down.z - node.z);
        let back = f64::from((cell_x - wx) * NODE);
        Some((
            (node.x + back, node.z),
            ((down.x - node.x) / length, (down.z - node.z) / length),
        ))
    }

    /// One column's cut by the network: `WorldGen::river` for a catchment
    /// order, and the order the column is cut with -- the brook-to-river
    /// between that its count of country makes it (`RiverOrder::between`).
    pub(super) fn catchment_cut(
        &self,
        gx: i32,
        gz: i32,
        land_height: f64,
    ) -> (RiverOrder, RiverCut) {
        let Some(reach) = self.catchment_reach(gx, gz) else {
            return (CATCHMENT, RiverCut::NONE);
        };
        let order = RiverOrder::between(reach.share);
        if reach.fade <= 0.0 || land_height < f64::from(SEA_LEVEL) + self.river_shore().0 {
            return (order, RiverCut::NONE);
        }
        let (x, z) = (f64::from(gx), f64::from(gz));
        let distance = reach.distance;
        let bank = if distance < order.half_width * super::banks::WIDEST {
            // No curvature: a link is straight, and its bend is the warp's.
            // The banks' own noise still makes cut banks on a straight reach
            // (`banks`'s last rejection), which is most of them.
            self.river_bank(&order, x, z, reach.side, distance, 0.0)
        } else {
            RiverBank::far(&order, distance)
        };
        let across = (distance / bank.edge).min(1.0);
        let channel = 1.0 - smoothstep(0.0, 1.0, across);
        let valley = 1.0 - smoothstep(0.0, 1.0, (distance / order.valley).min(1.0));
        let mask = self.river_on_land(land_height) * reach.fade;
        (
            order,
            RiverCut {
                channel: channel * mask,
                valley: valley * mask,
                mask,
                bank,
            },
        )
    }
}

/// How the broad country lies under a column, read off the network's own
/// nodes: what the land cover asks of the drainage (`lie`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Lie {
    /// The broad country here (`drainage_ground`), between the nodes round
    /// the column.
    pub ground: f64,
    /// Its slope, east and south, in blocks a block.
    pub slope: (f64, f64),
    /// How much of the floor of a closed hollow the column is in, 0 .. 1: a
    /// hollow of the broad country whose links end in a pit and never reach
    /// the sea, within `SUMP_FLOOR` of the pit's bottom.
    pub sump: f64,
}

/// How far above the bottom of a closed hollow a node may stand and still be
/// its floor, in blocks of the broad country, and how many links down it
/// may be from the pit. A hollow's sides are not its floor: a bog lies on
/// the flat bottom, and the slope round it drains into it.
const SUMP_FLOOR: f64 = 6.0;
const SUMP_LINKS: usize = 3;

impl WorldGen {
    /// The broad country under a planet column and the closed hollows in it.
    /// See `Lie`.
    ///
    /// **Between the nodes, not the noise**: the region the column's rivers
    /// were read from already holds the broad country at every node, so the
    /// height, the slope and the hollows cost four nodes and their
    /// neighbours, where `drainage_ground` at the column would be every
    /// field of the relief again.
    pub(super) fn catchment_lie(&self, gx: i32, gz: i32) -> Lie {
        let node = f64::from(NODE);
        let (fx, fz) = (
            f64::from(self.wrap_x(gx)) / node - 0.5,
            f64::from(gz) / node - 0.5,
        );
        let (ix, iz) = (fx.floor() as i32, fz.floor() as i32);
        let (tx, tz) = (fx - fx.floor(), fz - fz.floor());
        let (region, wx, wz) = self.region_of(ix, iz);
        let ground = |dx: i32, dz: i32| region.at(wx + dx, wz + dz).ground;
        let mut lie = Lie {
            ground: 0.0,
            slope: (0.0, 0.0),
            sump: 0.0,
        };
        for (dz, w_z) in [(0, 1.0 - tz), (1, tz)] {
            for (dx, w_x) in [(0, 1.0 - tx), (1, tx)] {
                let w = w_x * w_z;
                lie.ground += w * ground(dx, dz);
                lie.slope.0 += w * (ground(dx + 1, dz) - ground(dx - 1, dz)) / (2.0 * node);
                lie.slope.1 += w * (ground(dx, dz + 1) - ground(dx, dz - 1)) / (2.0 * node);
                lie.sump += w * Self::sump(&region, wx + dx, wz + dz);
            }
        }
        lie
    }

    /// How much of a closed hollow's floor a node is: 1 at a pit -- a node of
    /// land none of whose eight neighbours is lower -- easing to 0 at
    /// `SUMP_FLOOR` over it, for the nodes whose links reach the pit within
    /// `SUMP_LINKS`. Nought for a node that drains to the sea.
    fn sump(region: &Region, ix: i32, iz: i32) -> f64 {
        let start = region.at(ix, iz);
        let mut at = (ix, iz);
        for _ in 0..=SUMP_LINKS {
            let here = region.at(at.0, at.1);
            if here.outlet() {
                return 0.0;
            }
            if here.down == NO_LINK {
                return smoothstep(SUMP_FLOOR, 0.0, start.ground - here.ground);
            }
            let (dx, dz) = AROUND[here.down as usize];
            at = (at.0 + dx, at.1 + dz);
        }
        0.0
    }
}

#[cfg(test)]
#[path = "catchments_tests.rs"]
mod tests;

#[cfg(test)]
impl WorldGen {
    /// One node's link as the region `(rx, rz)` keeps it, for the tests: the
    /// graph itself, in planet blocks and lattice cells.
    pub(super) fn catchment_link_in(&self, rx: i32, rz: i32, ix: i32, iz: i32) -> CatchmentEdge {
        let region = self.catchment_region(rx, rz);
        let node = region.at(ix, iz);
        let (lx, lz) = if node.down == NO_LINK {
            (0, 0)
        } else {
            AROUND[node.down as usize]
        };
        let down = region.at(ix + lx, iz + lz);
        CatchmentEdge {
            from: (node.x, node.z),
            to: (down.x, down.z),
            cell: (ix, iz),
            down_cell: (ix + lx, iz + lz),
            acc: node.acc,
            flows: node.flows(),
            outlet: node.outlet(),
            steps: node.steps,
            ground: node.ground,
        }
    }

    /// One node's link, from the region that owns its cell.
    pub(super) fn catchment_link(&self, ix: i32, iz: i32) -> CatchmentEdge {
        let wrapped = self.wrap_cell(ix, NODE);
        let mut link =
            self.catchment_link_in(wrapped.div_euclid(CORE), iz.div_euclid(CORE), wrapped, iz);
        let shift = ix - wrapped;
        link.cell.0 += shift;
        link.down_cell.0 += shift;
        link
    }

    /// The lattice cells a region owns, for the tests that walk one.
    pub(super) fn catchment_cells(rx: i32, rz: i32) -> impl Iterator<Item = (i32, i32)> {
        (0..CORE).flat_map(move |k| (0..CORE).map(move |i| (rx * CORE + i, rz * CORE + k)))
    }
}

/// One node's link, as the tests read it.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CatchmentEdge {
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub cell: (i32, i32),
    pub down_cell: (i32, i32),
    pub acc: u16,
    pub flows: bool,
    pub outlet: bool,
    pub steps: u8,
    pub ground: f64,
}
