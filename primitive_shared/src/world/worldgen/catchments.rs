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
//! * **An outlet** is a node at or under the sea's level -- in the sea -- or a
//!   node beside a great river's line (`trunks`), whose last link is drawn
//!   on to the line itself (`Node::mouth`): a great river can be narrower
//!   than the lattice, and a node beside one is a node beside its water. A
//!   channel is drawn only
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
//!   as though they met it. The great river kept its wave in this edition's
//!   first cut, and that is what the owner found on the map: a wave's line
//!   is laid across the whole planet, sea and all, so a great river crossed
//!   the strait and went on on the next island exactly where it had stopped
//!   on the last. **The great rivers are a continent's drainage now**
//!   (`trunks`), counted without a cap on a lattice over the whole planet,
//!   and every network here drains into them or into the sea.
//! * **Descent on the real ground**, downs, grain and all. A down is thirty
//!   blocks over a fold four hundred metres away, and at the node spacing
//!   every hollow between two of them is a pit: the networks broke into
//!   pieces a few nodes long, each ending in a hollow. The broad country is
//!   what water finds its way across over the time a valley takes to form;
//!   the downs are what it cuts through on the way, and the valley does.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock};

use super::banks::{RiverBank, RiverCut};
use super::valleys::{mid, reached, Piece, Valley};
use super::scale::{Network, RiverOrder};
use super::{hash2, smoothstep, TileStore, WorldGen, WorldKey, SEA_LEVEL};

/// The spacing of the drainage lattice, in blocks: one node a pond cell, so a
/// pond's cell and a node's are one cell and a spring's pond is found by its
/// cell (`spring_in_cell`). It divides every lap (`planet::LAP_UNIT`), so the
/// lattice closes round a planet.
pub(super) const NODE: i32 = super::scale::EARTH_POND_CELL;

/// How far a node is moved about its cell, as a share of the cell either way.
/// Under a half, so two nodes never swap places and the eight neighbours of a
/// node are always the eight around it.
pub(super) const JITTER: f64 = 0.36;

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
///
/// **Seven, and it was five**: a column now reads the curve round the node
/// *below* each node of its window (`valleys::Piece`), and the node below
/// that for the curve's far end, from a window centred on the bent column,
/// which may be a cell off its own -- three more than the look, and the
/// ring kept is one wider than the halo.
const CORE: i32 = 64;

/// How far a new world's origin is kept from a region's border, in blocks:
/// an eighth of a region, a whole number of chunks. See
/// `WorldGen::clear_of_region_borders`.
const CLEAR_OF_BORDERS: i32 = CORE * NODE / 8;
const HALO: i32 = 7;
/// How far round a column's own node a column looks for an edge: the widest
/// valley (`RIVER.valley`) and a whole link.
const LOOK: i32 = 4;
const _: () = assert!(LOOK + 4 <= HALO + 1, "a column looks past what its region keeps");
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
pub(super) const AROUND: [(i32, i32); 8] = [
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
    catchment: Some(Network::Branches),
    course: None,
    meander: None,
    ..RIVER
};

/// The catchment's orders: the great rivers, a continent's drainage
/// (`trunks`), and the network that drains into them and into the sea.
pub(super) const CATCHMENT_RIVERS: [RiverOrder; 2] = [super::trunks::TRUNK, CATCHMENT];

/// How far a channel's line is pushed about, so a reach is not a smooth
/// curve from one link's middle to the next: a wavelength, and how deep in
/// an upland and on a lowland. **As deep as the country is low**: a lowland
/// river wanders over its floodplain and a mountain stream runs straight
/// down its gorge, which is a valley's floor as wide as its channel and no
/// room to wander in. Forty blocks everywhere, as it was, put the mountain
/// streams' bends through their own gorge walls.
///
/// The deepest is under a sixth of the wavelength, so the warp never folds
/// a line back over itself (two channels where one was drawn).
const BEND: (f64, f64, f64) = (300.0, 10.0, 46.0);

/// The broad country's rise over the sea at which the bend is a lowland's,
/// and at which it is an upland's.
const BEND_LOWLAND: (f64, f64) = (10.0, 45.0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Node {
    /// Where the node is, in planet blocks, unwrapped in the region's frame.
    x: f64,
    z: f64,
    /// The broad country here, the great river cut in (`drainage_ground`).
    ground: f64,
    /// Whether the water stops here: the sea, or a great river beside it.
    outlet: bool,
    /// Where a link into this node ends: the node itself, or for a node
    /// beside a great river the nearest point of the river's line. **A great
    /// river at its head is sixty blocks wide on a lattice of a hundred and
    /// twenty-eight**, so a node is seldom *in* its water; a brook drawn to
    /// the node beside it stopped up to half a link short of the river,
    /// standing water in a ditch, and drawn to the line it falls in.
    mouth: (f64, f64),
    /// Which of `AROUND` it drains to, or `NO_LINK`.
    down: u8,
    /// Links to an outlet, or `NEVER` past `REACH` or into a pit.
    steps: u8,
    /// Nodes of country draining through it, itself included, capped.
    acc: u16,
}

impl Node {
    fn outlet(&self) -> bool {
        self.outlet
    }

    /// Whether a channel is drawn from this node down its link.
    fn flows(&self) -> bool {
        self.down != NO_LINK
            && i32::from(self.steps) <= REACH
            && self.acc >= SPRING
            && !self.outlet()
    }
}

/// One stretch of a channel (`WorldGen::spans`): its line, and from its
/// start to its end how far from a brook to a river it is and how high the
/// broad country under it stands.
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub piece: Piece,
    pub share: (f64, f64),
    pub ground: (f64, f64),
    /// A spring's first half link, which fades in.
    pub spring: bool,
}

/// One region's nodes, with the ring round them. See the module note.
#[derive(PartialEq, Debug)]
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
    /// The region whose ring this thread last foresaw (`foresee_chunk`): a
    /// region holds a quarter of a million chunks, and all but the first of
    /// them ask nothing.
    static FORESEEN: std::cell::Cell<Option<Place>> = const { std::cell::Cell::new(None) };
    /// How long this thread has waited on a drainage graph -- a region, or a
    /// planet's great rivers -- since it last asked (`take_drainage_wait`).
    static WAITED: std::cell::Cell<std::time::Duration> = const { std::cell::Cell::new(std::time::Duration::ZERO) };
}

/// A region's slot in the shared store, made empty if there is none.
fn region_slot(key: Place) -> RegionSlot {
    let mut store = shared_regions()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    store
        .get_or_insert(key, || Arc::new(OnceLock::new()))
        .clone()
}

/// Counts a wait on a drainage graph against this thread.
pub(super) fn note_wait(waited: std::time::Duration) {
    WAITED.with(|total| total.set(total.get() + waited));
}

/// **How long this thread has waited on the drainage graphs** -- built them,
/// or stood while another thread did -- since it last asked, and the count
/// set back to nothing. What `the_worst_wait_on_a_region_riding_across_its_borders`
/// measures a chunk by: a chunk's own work is milliseconds, and the stall a
/// player feels is this.
pub fn take_drainage_wait() -> std::time::Duration {
    WAITED.with(|total| total.replace(std::time::Duration::ZERO))
}

/// How many threads build regions ahead of the players (`foresee_chunk`):
/// one. A region is seconds on it, a player is minutes from needing the next
/// one, and every thread more is a core taken from the chunk workers when a
/// crowd spreads out.
const FORESIGHT_THREADS: usize = 1;

/// A region to build ahead.
type Foresight = Box<dyn FnOnce() + Send>;

/// Hands a region to the foresight thread, started the first time it is
/// needed and kept for the life of the process: it holds nothing but its
/// queue between jobs.
fn foresight(job: Foresight) {
    static QUEUE: OnceLock<Mutex<std::sync::mpsc::Sender<Foresight>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (send, receive) = std::sync::mpsc::channel::<Foresight>();
        let receive = Arc::new(Mutex::new(receive));
        for n in 0..FORESIGHT_THREADS {
            let receive = receive.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("drainage-foresight-{n}"))
                .spawn(move || loop {
                    let job = receive
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .recv();
                    match job {
                        Ok(job) => job(),
                        Err(_) => return,
                    }
                });
            // No thread is no foresight: the region is then built where it
            // is asked, as it was before there was any.
            if let Err(e) = spawned {
                eprintln!("[world] could not start a drainage foresight thread: {e}");
            }
        }
        Mutex::new(send)
    });
    let _ = queue
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .send(job);
}

/// How many threads one drainage graph's country is read on: half the
/// machine, and four at the most -- the rest are the chunk workers', which
/// may be making the chunks of a region already built while this one is.
pub(super) fn build_threads() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get() / 2)
        .clamp(1, 4)
}

/// `in_parallel_on` on `build_threads` threads: the tests' maps.
#[cfg(test)]
pub(super) fn in_parallel<T: Sync, R: Send>(items: &[T], ask: impl Fn(&T) -> R + Sync) -> Vec<R> {
    in_parallel_on(items, build_threads(), ask)
}

/// `ask` of every item, on `threads` threads, in the items' order. What
/// each thread's caches held changes no answer: every question asked here
/// reads the slow fields exactly (`with_exact_slow_forgotten`).
///
/// **A run of `RUN` items at a time, to whichever thread is free**, not a
/// fixed share each. The items come in rows, pole to pole, and the share
/// was a contiguous slice: on two threads the planet's great rivers were
/// its northern half on one and its southern on the other, and on four the
/// two polar quarters -- ice, a question answered at once -- finished while
/// the two middle ones read every continent. A run is still neighbours
/// along a row, which share a thread's memory of the last column and tile;
/// `seam::read_seam_cells` hands out its cells the same way, for the same
/// reason. The answers are put back in the items' order, and no answer
/// depends on which thread asked it
/// (`the_great_rivers_are_the_same_on_one_thread_and_on_every_core`).
pub(super) fn in_parallel_on<T: Sync, R: Send>(items: &[T], threads: usize, ask: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    const RUN: usize = 32;
    let threads = threads.min(items.len().div_ceil(RUN));
    if threads <= 1 || items.len() < 64 {
        return items.iter().map(&ask).collect();
    }
    let next = AtomicUsize::new(0);
    let runs: Vec<(usize, Vec<R>)> = std::thread::scope(|scope| {
        let (ask, next) = (&ask, &next);
        let parts: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(move || {
                    let mut mine = Vec::new();
                    loop {
                        let from = next.fetch_add(RUN, Ordering::Relaxed);
                        if from >= items.len() {
                            break;
                        }
                        mine.push((from, items[from..(from + RUN).min(items.len())].iter().map(ask).collect::<Vec<R>>()));
                    }
                    mine
                })
            })
            .collect();
        parts.into_iter().flat_map(|part| part.join().expect("a drainage thread")).collect()
    });
    let mut runs = runs;
    runs.sort_unstable_by_key(|(from, _)| *from);
    runs.into_iter().flat_map(|(_, run)| run).collect()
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
    /// From the column, as the line's bend sees it, to the nearest point of
    /// the line: where to step to stand on the water (`trunk_mouth`).
    pub toward: (f64, f64),
    /// The lowest valley of every line near the column, as a height
    /// (`valleys::Valley`, `valleys::reached`): the union of the valleys,
    /// so two meeting at a confluence are one hollow and not a seam where
    /// the nearest line changes.
    pub carve: f64,
    /// The floor of the nearest line's valley, for its dry bed.
    pub floor: f64,
    /// How many times its width the channel is here for being an estuary's
    /// funnel (`trunks::Mouth`): one everywhere else.
    pub funnel: f64,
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
    /// The order `share` of the way from `low` to `high`, every number of a
    /// channel's between the two, on `template`'s identity.
    pub(super) fn blend(low: &RiverOrder, high: &RiverOrder, share: f64, template: RiverOrder) -> RiverOrder {
        let flow = super::currents::Flow {
            calm: lerp(f64::from(low.flow.calm), f64::from(high.flow.calm), share) as f32,
            rapid: lerp(f64::from(low.flow.rapid), f64::from(high.flow.rapid), share) as f32,
            reach: lerp(low.flow.reach, high.flow.reach, share),
        };
        RiverOrder {
            half_width: lerp(low.half_width, high.half_width, share),
            valley: lerp(low.valley, high.valley, share),
            depth: lerp(f64::from(low.depth), f64::from(high.depth), share).round() as i32,
            fades: (lerp(low.fades.0, high.fades.0, share), lerp(low.fades.1, high.fades.1, share)),
            flow,
            ..template
        }
    }

    /// The catchment river `share` of the way from a brook to a river: what a
    /// column of it is cut with. See `BROOK`.
    pub(super) fn between(share: f64) -> RiverOrder {
        RiverOrder {
            // **A brook's valley is a fold, not a wall**: no terrace on it
            // (`cut_order`), which reads `feeds` for exactly that. Nothing
            // else reads it of a catchment.
            feeds: if share < 0.5 { Some(0) } else { None },
            ..RiverOrder::blend(&BROOK, &RIVER, share, CATCHMENT)
        }
    }

    /// What a column `share` of the way along a network's widths is cut
    /// with: a great river's (`trunks`) or a brook's to a river's.
    pub(super) fn of_network(network: Network, share: f64) -> RiverOrder {
        match network {
            Network::Trunk => RiverOrder::trunk_between(share),
            Network::Branches => RiverOrder::between(share),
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
        let ground = self.broad_ground(gx, gz);
        let (great, cut) = self.network_cut(Network::Trunk, gx, gz, ground);
        self.cut_order(&great, gx, gz, ground, &cut)
    }

    /// The broad country at a planet column before any river is cut into it:
    /// what the great rivers' own lattice falls by (`trunks`), and what
    /// `drainage_ground` cuts them into.
    pub(super) fn broad_ground(&self, gx: i32, gz: i32) -> f64 {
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
        base + relief + self.rolling(gx, gz, highland) * land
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
    /// a column's question takes no lock at all. The region is usually
    /// already there when the first chunk asks: `foresee_chunk` built it in
    /// the background while the player was still in the region beside it.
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
        let cell = region_slot(key);
        let region = match cell.get() {
            Some(region) => region.clone(),
            None => {
                // Built outside the lock: the other regions stay readable
                // meanwhile. What this thread spends here -- building it,
                // or waiting on whoever is -- is the stall a chunk feels.
                let started = std::time::Instant::now();
                let region = cell
                    .get_or_init(|| Arc::new(self.build_region(rx, rz)))
                    .clone();
                note_wait(started.elapsed());
                region
            }
        };
        LAST_REGION.with(|last| *last.borrow_mut() = Some((key, region.clone())));
        region
    }

    /// **Builds the regions round a chunk before anyone asks for them**, on a
    /// thread of their own (`FORESIGHT_THREADS`): the region the chunk is in
    /// and the eight round it. What the server calls for every chunk it
    /// makes, so a player walking or riding toward a region's border finds
    /// the region past it already built -- a region is eight kilometres a
    /// side and seconds to build, and the eight round a player are started
    /// the moment the first chunk of the one he stands in is made: four
    /// kilometres at the least, minutes on a galloping horse, before any
    /// chunk of theirs is wanted. Nothing at all in any other world, or in an
    /// older edition.
    ///
    /// **The same region whoever builds it**: a region is a function of the
    /// seed and its own coordinates
    /// (`the_graph_is_the_seeds_and_the_same_from_every_region`), so the
    /// thread that builds it, and the order regions are built in, change
    /// nothing but when it is ready
    /// (`a_region_built_ahead_is_the_region_built_where_it_is_asked`).
    ///
    /// Rejected:
    /// * **Predicting the heading** and building only the region ahead. A
    ///   player turns, a horse is turned, a boat goes where the river goes;
    ///   the ring is eight regions where the heading was one or three, and
    ///   eight regions are a quarter of the store and none of the chunk
    ///   workers' time.
    /// * **Building on the chunk workers themselves**, a region as one more
    ///   job in their queue. A job of seconds in a queue of jobs of a
    ///   millisecond holds a worker the chunks nearest a player were waiting
    ///   for; a thread of its own spends a core the operating system shares
    ///   out, and a chunk worker is never the one that waits.
    /// * **Only making a region cheaper.** It is cheaper (`build_region` reads
    ///   its country on several cores), and a second is still a pause a
    ///   player feels on a horse; built ahead it is no pause at all.
    pub fn foresee_chunk(&self, pos: crate::types::ChunkPos) {
        if !self.catchments() {
            return;
        }
        let (gx, gz) = self.on_planet(
            pos.x * crate::types::CHUNK_SIZE_X as i32 + 8,
            pos.z * crate::types::CHUNK_SIZE_Z as i32 + 8,
        );
        let (gx, gz) = (self.wrap_x(gx), gz);
        let (rx, rz) = self.region_at(gx, gz);
        let here = (self.key(), rx, rz);
        if FORESEEN.with(|last| last.get() == Some(here)) {
            return;
        }
        FORESEEN.with(|last| last.set(Some(here)));
        // **Nearest first**: the one thread takes them in turn, and the
        // region whose border the chunk is nearest is the one a player
        // there reaches first.
        let side = NODE * CORE;
        let mut ring: Vec<(i64, i32, i32)> = (-1..=1)
            .flat_map(|dz| (-1..=1).map(move |dx| (rx + dx, rz + dz)))
            .map(|(x, z)| {
                let away = |v: i32, from: i32| i64::from((from * side - v).max(v - (from + 1) * side + 1).max(0));
                (away(gx, x).pow(2) + away(gz, z).pow(2), x, z)
            })
            .collect();
        ring.sort_unstable();
        let regions_round = (self.circumference().unwrap_or(i32::MAX) / side).max(1);
        for (_, x, z) in ring {
            let x = x.rem_euclid(regions_round);
            let cell = region_slot((self.key(), x, z));
            if cell.get().is_some() {
                continue;
            }
            let gen = self.clone();
            foresight(Box::new(move || {
                cell.get_or_init(|| Arc::new(gen.build_region(x, z)));
            }));
        }
    }

    /// The region that owns a planet column's lattice cell.
    pub(super) fn region_at(&self, gx: i32, gz: i32) -> (i32, i32) {
        let cell_x = self.wrap_cell(self.wrap_x(gx).div_euclid(NODE), NODE);
        (cell_x.div_euclid(CORE), gz.div_euclid(NODE).div_euclid(CORE))
    }

    /// **A new world's origin moved off the regions' borders**: to the
    /// nearest place at least `CLEAR_OF_BORDERS` from every border of the
    /// drainage regions, along each axis apart.
    ///
    /// A world's origin falls on the planet's round numbers -- the meridian
    /// half a lap round, the zone's row, a landing's longitude -- and a
    /// region is a round number of blocks too (`CORE` nodes of `NODE`), so
    /// the origin stood on a border, often on a corner: the spawn search's
    /// first rings, a few blocks either side of it, asked four regions where
    /// one would do. Measured in a debug build on seed 4242: the Large
    /// planet's origin was a corner of four regions and its spawn search
    /// built all of them (3.7 s), the landing at (0, 20) and the Medium
    /// planet's polar landing each stood on an edge and built two (4.1 s,
    /// 3.9 s); a region is a second or two apiece. Moved a kilometre at the
    /// most, which the spawn search's three kilometres round the origin take
    /// in their stride. Rejected: moving the regions' lattice off the round
    /// numbers instead, which moves every region and with it the sample of
    /// every test that walks one.
    pub(super) fn clear_of_region_borders(&self, (x, z): (i32, i32)) -> (i32, i32) {
        let side = CORE * NODE;
        let clear = |v: i32| {
            let into = v.rem_euclid(side);
            if into < CLEAR_OF_BORDERS {
                v + (CLEAR_OF_BORDERS - into)
            } else if into > side - CLEAR_OF_BORDERS {
                v - (into - (side - CLEAR_OF_BORDERS))
            } else {
                v
            }
        };
        // **On a globe, along the row only, and never round the lap.** The
        // origin's longitude is its column over its own row's parallel
        // (`planet::longitude_lap`), which is what keeps a landing where the
        // search read it; moved to another row, the same column is another
        // longitude -- by the origin's column times the change in one over
        // the parallel, which for a kilometre north at half a lap round a Small
        // planet is about four kilometres of slow fields -- and taken round the
        // equator's lap it is another again. A border left under the origin
        // in z costs the spawn search a second region, which is time and
        // not ground. The globe's regions belong on the latitude-longitude
        // lattice (`docs/world/sphere_plan.md`, step 2b), where this goes.
        if self.globe() {
            return (clear(x), z);
        }
        (self.wrap_x(clear(self.wrap_x(x))), clear(z))
    }

    /// Whether the region `(rx, rz)` is built and kept, for the tests that
    /// hold the foresight to its word.
    #[cfg(test)]
    pub(super) fn region_ready(&self, rx: i32, rz: i32) -> bool {
        region_slot((self.key(), rx, rz)).get().is_some()
    }

    /// The region `(rx, rz)` as the process keeps it.
    #[cfg(test)]
    pub(super) fn region_kept(&self, rx: i32, rz: i32) -> Arc<Region> {
        self.catchment_region(rx, rz)
    }

    /// A region's nodes, worked out over its margin. See the module note.
    ///
    /// **Its country read on several cores** (`in_parallel`): the ground
    /// under twenty-five thousand nodes is nearly all of a region's cost, and
    /// every node's is its own question. The numbers before and after are in
    /// the CHANGELOG.
    pub(super) fn build_region(&self, rx: i32, rz: i32) -> Region {
        let circumference = self.circumference().unwrap_or(i32::MAX);
        let (x0, z0) = (rx * CORE - MARGIN, rz * CORE - MARGIN);
        let side = SIDE as usize;
        let places: Vec<(f64, f64)> = (0..SIDE)
            .flat_map(|k| (0..SIDE).map(move |i| (i, k)))
            .map(|(i, k)| self.node_position(x0 + i, z0 + k))
            .collect();
        // **The first region a process builds is read on every core**: it is
        // the one under the spawn, which a new world's spawn search builds
        // with nothing else running and a reopened world's first chunks all
        // wait on, every chunk worker blocked on its slot. Half the machine
        // (`build_threads`) is for the regions after, built ahead of a
        // player while the chunk workers make the country already built.
        static FIRST_BUILT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let threads = if FIRST_BUILT.swap(true, std::sync::atomic::Ordering::Relaxed) {
            build_threads()
        } else {
            std::thread::available_parallelism().map_or(1, |n| n.get())
        };
        let mut nodes = in_parallel_on(&places, threads, |&(x, z)| {
            let gx = (x.round() as i64).rem_euclid(i64::from(circumference)) as i32;
            // **The slow fields read exactly at the node**, not blended
            // off their tiles: a region's window is twenty kilometres a
            // side, eighty tiles to a row of nodes against the sixty-four
            // a thread keeps, so a row walked through the tiles built
            // every tile again for every node -- twenty-five lattice
            // points of the plates for one -- and one region took
            // minutes. Exactly, it is one point a node.
            let gz = z.round() as i32;
            let ground = self.with_exact_slow_forgotten(gx, gz, || self.drainage_ground(gx, gz));
            let mouth = if ground <= f64::from(SEA_LEVEL) + OUTLET {
                Some((x, z))
            } else {
                self.trunk_mouth(gx, gz).map(|(dx, dz)| (x + dx, z + dz))
            };
            Node {
                x,
                z,
                ground,
                outlet: mouth.is_some(),
                mouth: mouth.unwrap_or((x, z)),
                down: NO_LINK,
                steps: NEVER,
                acc: 0,
            }
        });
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
    pub(super) fn network_reach(&self, network: Network, gx: i32, gz: i32) -> Option<Reach> {
        match network {
            Network::Trunk => self.trunk_reach(gx, gz),
            Network::Branches => self.catchment_reach(gx, gz),
        }
    }

    /// `network_reach` of the brooks and rivers.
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
        let (x, z) = (f64::from(gx), f64::from(gz));
        let node = f64::from(NODE);
        // The region that owns the column's own cell, and the column in its
        // frame: the same x a lap round, if the cell's index was.
        let (cx, cz) = ((x / node).floor() as i32, (z / node).floor() as i32);
        let (region, wx, _) = self.region_of(cx, cz);
        let shift = f64::from((wx - cx) * NODE);
        // The line pushed about by a slow warp (`BEND`), as deep as the
        // country round the column is low: the four nodes round it, read
        // as a bilinear patch so the depth has no seam, and nothing at all
        // beside an outlet, where a channel has to end on the water it falls
        // into and not a bend's depth to one side of it.
        let (fx, fz) = ((x + shift) / node - 0.5, z / node - 0.5);
        let (i0, k0) = (fx.floor() as i32, fz.floor() as i32);
        let (u, v) = (fx - f64::from(i0), fz - f64::from(k0));
        let mut low = 0.0;
        let mut open = 0.0;
        for (di, dk, w) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
            let n = region.at(i0 + di, k0 + dk);
            low += w * smoothstep(BEND_LOWLAND.1, BEND_LOWLAND.0, n.ground - f64::from(SEA_LEVEL));
            open += w * if n.outlet { 0.0 } else { 1.0 };
        }
        let (wavelength, upland, lowland) = BEND;
        let depth = (upland + (lowland - upland) * low) * open;
        let (px, pz) = match self.lap() {
            Some(lap) => (
                x + lap.noise2(&self.warp_noise, x, z, 1.0 / wavelength, (511.0, -511.0)) * depth,
                z + lap.noise2(&self.warp_noise, x, z, 1.0 / wavelength, (-528.0, 528.0)) * depth,
            ),
            None => (x, z),
        };
        let p = (px + shift, pz);
        let (ix, iz) = ((p.0 / node).floor() as i32, (p.1 / node).floor() as i32);
        let widest = RIVER.valley;
        let mut best: Option<(f64, Reach)> = None;
        let mut carve = f64::INFINITY;
        // **Every node whose link could bring a curve near**: a node's
        // pieces lie round it and round the node it drains to, so the window
        // is a node wider than the look (`HALO`).
        for dz in -(LOOK + 1)..=LOOK + 1 {
            for dx in -(LOOK + 1)..=LOOK + 1 {
                let (ni, nk) = (ix + dx, iz + dz);
                for Span { piece, share: (s0, s1), ground: (g0, g1), spring } in self.spans(&region, ni, nk).into_iter().flatten() {
                    let reach_c = (p.0 - piece.c.0).hypot(p.1 - piece.c.1);
                    if reach_c - piece.radius() > widest {
                        continue;
                    }
                    let near = piece.nearest(p);
                    if near.distance > widest {
                        continue;
                    }
                    let share = lerp(s0, s1, near.s);
                    let ground = lerp(g0, g1, near.s);
                    let order = RiverOrder::between(share);
                    let fade = smoothstep(
                        f64::from(SEA_LEVEL) + order.fades.0,
                        f64::from(SEA_LEVEL) + order.fades.1,
                        ground,
                    );
                    // **A spring comes up, it does not start at full width**:
                    // its first half link fades in.
                    let wet = if spring { fade * smoothstep(0.0, 1.0, near.s) } else { fade };
                    let valley = Valley::of(order.half_width, share, ground, wet);
                    carve = carve.min(reached(valley.height_at(near.distance), near.distance, widest));
                    // The nearest *for its width*: a column between a brook
                    // and the river it joins belongs to the river sooner
                    // than the blocks say.
                    let rank = near.distance / order.half_width;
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
                            funnel: 1.0,
                        },
                    ));
                }
            }
        }
        best.map(|(_, reach)| Reach { carve, ..reach })
    }

    /// **The stretches of channel a node's link lays** (`valleys::Piece`):
    /// up to two -- a spring's own first half link, straight; and the curve
    /// from the middle of its link round the node below to the middle of
    /// that node's link, or the last half link straight into an outlet.
    /// Nothing for a node that does not flow. Every stretch of every channel
    /// is laid by exactly one node, so a column reading a window of nodes
    /// reads every stretch near it once.
    fn spans(&self, region: &Region, ni: i32, nk: i32) -> [Option<Span>; 2] {
        let here = region.at(ni, nk);
        if !here.flows() {
            return [None, None];
        }
        let at = |n: &Node| (n.x, n.z);
        let end = |n: &Node| if n.outlet { n.mouth } else { (n.x, n.z) };
        let (lx, lz) = AROUND[here.down as usize];
        let down = region.at(ni + lx, nk + lz);
        let into = mid(at(here), end(down));
        let (s_here, s_down) = (share(here.acc), share(down.acc));
        let s_into = lerp(s_here, s_down, 0.5);
        let g_into = lerp(here.ground, down.ground, 0.5);
        let spring = self.springs_here(region, ni, nk).then(|| Span {
            piece: Piece::straight(at(here), into),
            share: (s_here, s_into),
            ground: (here.ground, g_into),
            spring: true,
        });
        let onward = if down.outlet {
            Span { piece: Piece::straight(into, down.mouth), share: (s_into, s_down), ground: (g_into, down.ground), spring: false }
        } else {
            let (mx, mz) = AROUND[down.down as usize];
            let below = region.at(ni + lx + mx, nk + lz + mz);
            Span {
                piece: Piece::round(into, at(down), mid(at(down), end(below))),
                share: (s_into, lerp(s_down, share(below.acc), 0.5)),
                ground: (g_into, lerp(down.ground, below.ground, 0.5)),
                spring: false,
            }
        };
        [spring, Some(onward)]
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
    ///
    /// The great rivers are cut the same way off their own graph
    /// (`trunk_reach`): what is a distance to a link and a share of a width
    /// is the same question at either size.
    pub(super) fn network_cut(
        &self,
        network: Network,
        gx: i32,
        gz: i32,
        land_height: f64,
    ) -> (RiverOrder, RiverCut) {
        let Some(reach) = self.network_reach(network, gx, gz) else {
            return (RiverOrder::of_network(network, 0.0), RiverCut::NONE);
        };
        let mut order = RiverOrder::of_network(network, reach.share);
        // **An estuary is the river's mouth widened** (`trunks::Mouth`): a
        // funnel of tidal water opening to the sea, deeper as it widens.
        if reach.funnel > 1.0 {
            order.half_width *= reach.funnel;
            order.depth += (reach.funnel.ln() * 2.0).round() as i32;
        }
        // In the sea there is nothing to cut, and no valley under the water:
        // a valley's floor is over the sea's level everywhere.
        if land_height < f64::from(SEA_LEVEL) + self.river_shore().0 {
            return (order, RiverCut::NONE);
        }
        let (x, z) = (f64::from(gx), f64::from(gz));
        let distance = reach.distance;
        let bank = if distance < order.half_width * super::banks::WIDEST {
            // No curvature: the line's bend is its own and the warp's. The
            // banks' own noise still makes cut banks on a gentle reach
            // (`banks`'s last rejection), which is most of them.
            self.graph_bank(&order, x, z, reach.side, distance)
        } else {
            RiverBank::far(&order, distance)
        };
        let across = (distance / bank.edge).min(1.0);
        let channel = 1.0 - smoothstep(0.0, 1.0, across);
        let valley = 1.0 - smoothstep(0.0, 1.0, (distance / order.valley).min(1.0));
        let on_land = self.river_on_land(land_height);
        // **And none under the polar cap**: the sheet stands over the country
        // as land does, so the land's own test let a channel run on across
        // it -- a great river's last link, from the margin out to its node on
        // the ice (`trunks::ON_THE_CAP`), was a channel cut through the white.
        // A river leaves the ice at its front; it does not lie on top of it.
        let on_land = on_land * (1.0 - self.polar_cap(gx, gz));
        let mask = on_land * reach.fade;
        // **The bed follows the valley's floor** where the river is dry: a
        // stream bed a block and a half into it, and the sea-level channel
        // only as the country lets the water in. A bed cut part of the way
        // toward the sea's level, as the fade once cut it, was a dry trench a
        // dozen blocks deep down the floor of every upland valley.
        let wet_bed = f64::from(SEA_LEVEL - order.depth);
        let dry_bed = reach.floor - super::valleys::DRY_BED;
        let bed = dry_bed + (wet_bed - dry_bed) * reach.fade;
        (
            order,
            RiverCut {
                channel: channel * mask,
                valley: valley * mask,
                mask,
                bank,
                carve: reach.carve,
                bed,
                groove: channel * on_land,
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
            to: if down.outlet { down.mouth } else { (down.x, down.z) },
            cell: (ix, iz),
            down_cell: (ix + lx, iz + lz),
            acc: node.acc,
            flows: node.flows(),
            outlet: node.outlet(),
            steps: node.steps,
            ground: node.ground,
        }
    }

    /// The stretches of channel a node of region `(rx, rz)` lays, as a
    /// column reads them (`spans`).
    pub(super) fn catchment_spans_in(&self, rx: i32, rz: i32, ix: i32, iz: i32) -> [Option<Span>; 2] {
        self.spans(&self.catchment_region(rx, rz), ix, iz)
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
