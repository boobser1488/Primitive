//! **The seam of a globe**: the one line where the ground does not meet
//! itself (`docs/world/sphere_plan.md`, decision 3).
//!
//! A globe's rows are rings of their parallels (`Wrap::rings`), and every
//! field the generator reads on the walked grid -- the hills, the caves, the
//! sites, the brooks -- is a function of the column, closed round the
//! equator's lap and not round a row's ring. Read round a ring, such a field
//! comes back to its start somewhere a different number: there has to be a
//! cut. The slow fields are read on the ball and close by themselves (`far_on_
//! ball`, and the slow lattice in longitude, `scale::slow_uncached`), so the
//! cut is the local fields' alone -- and a cut on land is a cliff of
//! noise, a tree sliced in half and a cave that ends in a wall.
//!
//! **So the cut runs under open sea**, from the northern ice to the
//! southern, and nowhere else does a column disagree with its neighbour.
//! Every planet column is read in the copy of its row's ring that begins at
//! the cut and holds home (`WorldGen::round_from_cut`): the local fields
//! run unbroken from the cut eastward all the way round to the cut again.
//!
//! ## How the path is found
//!
//! On a grid of whole degrees, a cell is land if the overview's ground
//! (`land_before_rivers`, the slow fields exact) stands over the sea, and
//! **open** if no land stands within `CLEAR_BLOCKS` of it, east-west
//! measured along the parallel. Then a search row by row from the northern
//! cap's edge to the southern's: the seam crosses each row of the grid once,
//! moving at most `MAX_LEAN` cells east or west from the row before, and
//! every cell the segment between the two rows passes over must be open. Of
//! the paths that are, the shortest in blocks on the ball. Inside the caps
//! (`POLAR_CAP`, ice whatever the sea does) it runs straight to the pole.
//!
//! **One crossing a row**, because a cut is a column of each row of chunks:
//! a seam that doubled back on itself would be two cuts in one ring. Step
//! 0's census searched four ways and found an open path on every seed of
//! every size; the row-by-row search is stricter only where a strait winds
//! north and back, and `MAX_LEAN` lets it lean a long way first.
//!
//! **Where no open path exists** the search takes the one through the
//! fewest closed cells and counts them (`Seam::drowned`). The plan's
//! answer is to drown that strait in the slow fields before the globe is
//! drawn; no seed of step 0's census or of this step's tests has needed it,
//! and the drowning itself is not built yet (the notes of step 3 say so).
//!
//! Rejected: **the antimeridian of home as the cut**, which is what the
//! globe had before this. It is the meridian a new player is furthest from,
//! but nothing keeps it off a continent: on seed 1 of a Small globe it
//! crossed the northern one, and the walked ground stepped by the shear --
//! seventy blocks at forty-five degrees -- across a meadow. Rejected too:
//! **closing every local field round each ring** (a lattice of whole cells
//! per ring). Two neighbouring rows would then be two different lattices,
//! and the ground would step at *every* chunk row far from home instead of
//! at one line in the sea.
//!
//! **Deterministic from the seed and the landing**: the land is read at the
//! copy of each column nearest home, so two worlds of one seed landed in
//! two places can draw their seams through different cells of the same
//! ocean. Both are in open sea; the seam is stored with the world in step 4
//! (the origin file and `Welcome`), so a world never has to find it twice.

use super::planet::POLAR_CAP;
use super::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The search's grid: whole degrees, as the census's.
const COLUMNS: usize = 360;
const ROWS: usize = 180;

/// How much sea the seam keeps either side, in blocks: a kilometre.
pub(super) const CLEAR_BLOCKS: f64 = 1_000.0;

/// How many cells east or west the seam may move between two rows of the
/// grid. Four degrees of longitude a degree of latitude lets it slant at
/// seventy-six degrees from the meridian at the equator and follow an ocean
/// that runs north-east, which the Atlantic does; more would let it run
/// nearly along a parallel, where a cut through a chunk row is a long
/// slanted line and not a crossing.
const MAX_LEAN: i32 = 4;

/// What a closed cell costs the search, in blocks: more than any open path
/// round the planet, so a path through land is taken only when there is no
/// other, and then through as few cells of land as there are.
const CLOSED: f64 = 1.0e12;


/// A globe's seam: its longitude at every row of the grid. See the module
/// note.
#[derive(Debug, Clone, PartialEq)]
pub struct Seam {
    /// Laps east of the date line at the middle of each grid row, north to
    /// south, unwrapped: a row's value differs from the one before by under
    /// a lap's half, so reading between two never runs the wrong way round.
    longitudes: Vec<f64>,
    /// How many closed cells the path had to cross: nought where the sea
    /// let it through.
    drowned: u32,
    /// The same path as it is kept and sent (`SeamPath`).
    path: SeamPath,
}

/// **A seam as the world keeps it**: the grid column it crosses the first
/// row at, and how far it leans at every row after, four bits a row. The
/// search's path is whole cells of the grid and leans at most `MAX_LEAN` a
/// row, so this is the whole of it and not an approximation: `Seam::of`
/// rebuilds every longitude to the bit, which is what lets the server's
/// file, the client's `Welcome` and a search made today agree on the cut to
/// the block.
///
/// Stored in the origin file (`seam` line) and carried in
/// `WorldOrigin::seam`, so **a world finds its seam once, when it is made,
/// and never again**: the search may change -- step 3's did twice in a
/// day -- and a world already played must not have its cut moved under a
/// raft by a build that searches a little differently.
///
/// Rejected: the 180 longitudes as numbers. Twelve hundred bytes on every
/// `Welcome` against ninety-eight, and a `WorldOrigin` that is no longer
/// `Copy` -- every place a client holds the welcome would have to clone it
/// -- to carry a path that was never anything but whole cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SeamPath {
    /// The grid column the seam crosses the northernmost row at, unwrapped
    /// (it may stand a little outside 0 .. 360).
    north: i16,
    /// `Seam::drowned`.
    drowned: u16,
    /// Row `r + 1`'s lean from row `r`, plus `MAX_LEAN`, in the four bits
    /// at `4 * (r % 16)` of word `r / 16`.
    leans: [u64; LEAN_WORDS],
}

/// Enough words for a lean between every two rows at four bits each.
const LEAN_WORDS: usize = (ROWS - 1).div_ceil(16);

impl SeamPath {
    /// The path through these unwrapped grid columns, one a row.
    fn through(columns: &[i32], drowned: u32) -> Self {
        let mut leans = [0u64; LEAN_WORDS];
        for (row, pair) in columns.windows(2).enumerate() {
            let lean = (pair[1] - pair[0]).clamp(-MAX_LEAN, MAX_LEAN) + MAX_LEAN;
            leans[row / 16] |= (lean as u64) << (4 * (row % 16));
        }
        Self { north: columns[0] as i16, drowned: drowned.min(u32::from(u16::MAX)) as u16, leans }
    }

    /// The unwrapped grid column of every row. A lean past `MAX_LEAN` -- a
    /// file or a message no search wrote -- is read as the most there is.
    fn columns(&self) -> Vec<i32> {
        let mut at = i32::from(self.north);
        let mut columns = Vec::with_capacity(ROWS);
        columns.push(at);
        for row in 0..ROWS - 1 {
            let nibble = ((self.leans[row / 16] >> (4 * (row % 16))) & 0xf) as i32;
            at += (nibble - MAX_LEAN).clamp(-MAX_LEAN, MAX_LEAN);
            columns.push(at);
        }
        columns
    }

    /// As the origin file writes it: `north drowned` and a digit a row,
    /// the lean plus four.
    pub fn to_text(&self) -> String {
        let columns = self.columns();
        let leans: String = columns.windows(2).map(|p| char::from(b'0' + (p[1] - p[0] + MAX_LEAN) as u8)).collect();
        format!("{} {} {leans}", self.north, self.drowned)
    }

    /// `to_text` read back; `None` for anything it would not have written.
    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let north: i16 = words.next()?.parse().ok()?;
        let drowned: u16 = words.next()?.parse().ok()?;
        let leans = words.next()?;
        if words.next().is_some() || leans.len() != ROWS - 1 {
            return None;
        }
        let mut columns = vec![i32::from(north)];
        for digit in leans.bytes() {
            let lean = i32::from(digit) - i32::from(b'0') - MAX_LEAN;
            if !(-MAX_LEAN..=MAX_LEAN).contains(&lean) {
                return None;
            }
            columns.push(columns[columns.len() - 1] + lean);
        }
        Some(Self::through(&columns, u32::from(drowned)))
    }
}

impl Seam {
    /// The seam a kept path draws: the longitudes as the search made them,
    /// to the bit (`(column + 0.5) / COLUMNS`, as `find_seam` writes them).
    pub fn of(path: SeamPath) -> Self {
        let longitudes = path.columns().into_iter().map(|c| (f64::from(c) + 0.5) / COLUMNS as f64).collect();
        Seam { longitudes, drowned: u32::from(path.drowned), path }
    }

    /// The path to keep and to send. See [`SeamPath`].
    pub fn path(&self) -> SeamPath {
        self.path
    }
    /// Where the seam crosses a parallel, in laps east of the date line,
    /// 0 .. 1: read between the grid's rows, and straight on past the first
    /// and the last into the caps.
    pub fn longitude_at(&self, degrees_north: f64) -> f64 {
        let at = (90.0 - degrees_north) * (ROWS as f64 / 180.0) - 0.5;
        let at = at.clamp(0.0, (ROWS - 1) as f64);
        let (low, share) = (at.floor() as usize, at.fract());
        let high = (low + 1).min(ROWS - 1);
        let longitude = self.longitudes[low] + (self.longitudes[high] - self.longitudes[low]) * share;
        longitude.rem_euclid(1.0)
    }

    /// How many cells of land or of narrow sea the seam crosses: nought for
    /// a seam under open water from ice to ice.
    pub fn drowned(&self) -> u32 {
        self.drowned
    }
}

/// Every seam found in this process, by world and landing. A seam costs a
/// few thousand reads of the overview's ground -- 3 to 10 s of `--profile
/// quick` from a Small globe to the Earth (`find_seam`) -- so a server asks
/// once, and so does a test that draws a hundred chunks of one globe.
type SeamKey = (super::WorldKey, (i32, i32));
static SEAMS: OnceLock<Mutex<HashMap<SeamKey, Arc<Seam>>>> = OnceLock::new();

/// Every world's cuts made in this process (`WorldGen::cuts`), by world,
/// landing and seam.
type CutsKey = (super::WorldKey, (i32, i32), Option<SeamPath>);
static CUTS: OnceLock<Mutex<HashMap<CutsKey, crate::wrap::Cuts>>> = OnceLock::new();

thread_local! {
    /// The last cuts this thread asked for, so a `wrap` takes no lock.
    static LAST_CUTS: std::cell::RefCell<Option<(CutsKey, crate::wrap::Cuts)>> = const { std::cell::RefCell::new(None) };
    /// Set while this thread finds a seam: the ground it reads must not ask
    /// for the seam it is finding (`WorldGen::seam` answers `None`, and the
    /// cut falls back to the meridian opposite home).
    static FINDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The last seam this thread asked for, so a column does not take the
    /// lock.
    static LAST: std::cell::RefCell<Option<(SeamKey, Arc<Seam>)>> = const { std::cell::RefCell::new(None) };
}

impl WorldGen {
    /// **This globe's seam**, found the first time it is asked and kept;
    /// `None` on a world that is not a globe. See the module note.
    pub fn seam(&self) -> Option<Arc<Seam>> {
        if !self.globe() || FINDING.with(std::cell::Cell::get) {
            return None;
        }
        // **The world's own, where it has one**: read back from its origin
        // file or its `Welcome` (`WorldGen::with_origin`), and never
        // searched again. See `SeamPath`.
        if let Some(kept) = &self.kept_seam {
            return Some(kept.clone());
        }
        let key = (self.key(), self.planet_origin);
        if let Some(seam) = LAST.with(|last| last.borrow().as_ref().filter(|(at, _)| *at == key).map(|(_, s)| s.clone())) {
            return Some(seam);
        }
        let seams = SEAMS.get_or_init(Default::default);
        let kept = seams.lock().map(|seams| seams.get(&key).cloned()).unwrap_or(None);
        let seam = match kept {
            Some(seam) => seam,
            None => {
                // Found outside the lock: two threads may both find it, and
                // both find the same path.
                FINDING.with(|f| f.set(true));
                let found = Arc::new(self.find_seam());
                FINDING.with(|f| f.set(false));
                if let Ok(mut seams) = seams.lock() {
                    seams.entry(key).or_insert_with(|| found.clone()).clone()
                } else {
                    found
                }
            }
        };
        LAST.with(|last| *last.borrow_mut() = Some((key, seam.clone())));
        Some(seam)
    }

    /// **Where the row of world z `gz` is cut**, in the world's own x and in
    /// the server's range (`wrap`): the chunk edge where its local fields
    /// meet themselves round the ring. `None` off a globe. For the
    /// scenarios that row over it, and for a picture of it.
    pub fn seam_x(&self, gz: i32) -> Option<i32> {
        if !self.globe() {
            return None;
        }
        let pz = gz.wrapping_add(self.planet_origin.1);
        let x = self.cut_column(pz) - self.planet_origin.0;
        Some(self.wrap().wrap_block(x, crate::wrap::Row::of_block(gz)))
    }

    /// **Every chunk row's cut in the world's own x, pole to pole**: the
    /// west end of the row's range in `wrap` (`Wrap::rings_from_cuts`).
    /// Made once for a world, its landing and its seam -- a Small globe's
    /// four thousand rows, the Earth's 1.25 million (five megabytes, made
    /// in a fraction of a second) -- and kept for the process, so `wrap`
    /// stays a `Copy` and a server's hundred calls a tick cost a look in a
    /// thread's last answer. Without a seam yet (while one is being found,
    /// or a landing searched: `without_seam`) the cuts are the meridian
    /// opposite home, kept apart from the seam's by the key.
    pub(super) fn cuts(&self, lap: super::planet::Lap, rings: crate::wrap::Wrap) -> crate::wrap::Cuts {
        let seam = self.seam().map(|seam| seam.path());
        let key = (self.key(), self.planet_origin, seam);
        if let Some(cuts) = LAST_CUTS.with(|last| last.borrow().as_ref().filter(|(at, _)| *at == key).map(|(_, c)| *c)) {
            return cuts;
        }
        let table = CUTS.get_or_init(Default::default);
        let kept = table.lock().map(|t| t.get(&key).copied()).unwrap_or(None);
        let cuts = kept.unwrap_or_else(|| {
            let (size, quarter) = (CHUNK_SIZE_Z as i32, lap.circumference() / 4);
            let equator = rings.poles().map_or(0.0, |(north, south)| (north + south) / 2.0) as i32;
            let first = (equator - quarter).div_euclid(size);
            let last = (equator + quarter).div_euclid(size);
            let west: Vec<i32> =
                (first..=last).map(|row| self.cut_column(row * size + self.planet_origin.1) - self.planet_origin.0).collect();
            let cuts = crate::wrap::Cuts { first, west: Box::leak(west.into_boxed_slice()) };
            match table.lock() {
                Ok(mut t) => *t.entry(key).or_insert(cuts),
                Err(_) => cuts,
            }
        });
        LAST_CUTS.with(|last| *last.borrow_mut() = Some((key, cuts)));
        cuts
    }

    /// **`ask`, with no seam asked for**: the cut falls back to the
    /// meridian opposite home, as while a seam is being found. For the
    /// landing searches (`WorldGen::laid_new_in`), which read a globe with
    /// its origin not yet placed -- each origin is another key, and a
    /// search that asked for the seam of the origin it was looking from
    /// paid a whole seam's search for an origin it then moved, before the
    /// world's own. The search reads the slow fields and the coast, which
    /// no cut moves, and the copy of each column nearest its own meridian.
    pub(super) fn without_seam<R>(ask: impl FnOnce() -> R) -> R {
        let was = FINDING.with(|f| f.replace(true));
        let answer = ask();
        FINDING.with(|f| f.set(was));
        answer
    }

    /// The column of planet row `pz` where its ring is cut: on a chunk edge,
    /// the copy at or west of home, so the ring read from it holds home.
    /// The meridian opposite home where there is no seam yet.
    pub(super) fn cut_column(&self, pz: i32) -> i32 {
        let size = CHUNK_SIZE_X as i32;
        let middle = pz.div_euclid(CHUNK_SIZE_Z as i32) * CHUNK_SIZE_Z as i32 + CHUNK_SIZE_Z as i32 / 2;
        let ring = self.ring_of(middle) as i32;
        let origin = self.planet_origin.0;
        let longitude = match self.seam() {
            Some(seam) => seam.longitude_at(self.degrees_north(middle)),
            None => (self.home_longitude() + 0.5).rem_euclid(1.0),
        };
        let column = (self.column_of_longitude(longitude, middle).floor() as i32).div_euclid(size) * size;
        if column > origin {
            column - ring
        } else {
            column
        }
    }

    /// **A planet column in the copy of its ring the generator reads**: from
    /// the cut eastward, one ring, home inside it. The column itself on a
    /// cylinder, which is closed by its fields (`planet`) and has no cut.
    pub(super) fn round_from_cut(&self, px: i32, pz: i32) -> i32 {
        if !self.globe() {
            return px;
        }
        let middle = pz.div_euclid(CHUNK_SIZE_Z as i32) * CHUNK_SIZE_Z as i32 + CHUNK_SIZE_Z as i32 / 2;
        let ring = self.ring_of(middle) as i32;
        let cut = self.cut_column(pz);
        cut + (px - cut).rem_euclid(ring)
    }

    /// **The column a globe draws a longitude at**, in planet row `pz`: the
    /// column of that longitude (`column_of_longitude`) taken round the
    /// row's *parallel* into the copy from the cut. The inverse of reading a
    /// drawn column's longitude (`round_from_cut`, then `longitude_lap`) to
    /// the block, everywhere but the few dozen blocks at the cut where the
    /// ring and the parallel disagree.
    ///
    /// **Round the parallel, not the ring.** A column and the same column a
    /// ring over are one block, but they are not one longitude: longitude
    /// is read over the parallel (`parallel_of`). Taken round the ring, a
    /// longitude between the cut and the meridian opposite home came back
    /// as many blocks off as the ring and the parallel differ -- up to half
    /// a chunk and half a chunk row's change of the parallel, fifty blocks
    /// at seventy degrees on Small.
    pub(super) fn drawn_column_of_longitude(&self, longitude_lap: f64, pz: i32) -> f64 {
        let near = self.column_of_longitude(longitude_lap, pz);
        let cut = f64::from(self.cut_column(pz));
        cut + (near - cut).rem_euclid(self.parallel_of(pz))
    }

    /// **Whether a column is ground the seam must keep a kilometre from**:
    /// over the sea, and not ice. The cap's sheet, its pack and its floes
    /// are read on the ball (`Lap::noise_on_ball`), so a cut through them
    /// is no cut at all, and the seam's two ends are where they begin --
    /// seed 1337's ran into the pack at sixty-nine degrees south, floes a
    /// block over the sea, which is what "ice to ice" means.
    pub(super) fn ground_for_the_seam(&self, px: i32, pz: i32) -> bool {
        let (ground, _) = self.with_exact_slow_forgotten(px, pz, || self.land_before_rivers(px, pz));
        ground > f64::from(SEA_LEVEL) && self.polar_cap(px, pz) <= 0.0
    }

    /// **Whether one cell of the grid is land the seam keeps clear of**, in
    /// either copy of its column that a ring cut anywhere can draw: the one
    /// nearest home and the one a parallel away on the far side of it. The
    /// local fields are not the same in the two, and which one a chunk reads
    /// depends on the cut being found -- judged in one copy only, seed 1337
    /// drew a seam whose cut stood beside a hill of the other. The other copy
    /// is a *parallel* away, which is the same longitude
    /// (`drawn_column_of_longitude`).
    fn seam_cell_is_land(&self, lap: super::planet::Lap, cell: usize) -> bool {
        let (row, column) = (cell / COLUMNS, cell % COLUMNS);
        let (px, pz) = self.column_at(lap, grid_latitude(row), grid_longitude(column));
        let parallel = self.parallel_of(pz).round() as i32;
        let other = if px > self.planet_origin.0 { px - parallel } else { px + parallel };
        [px, other].into_iter().any(|px| self.ground_for_the_seam(px, pz))
    }

    /// **These cells of the grid read exactly**, on every thread the machine
    /// has, into `known`; `progress` told how many are done while they are
    /// read.
    ///
    /// The cells are taken by the threads a run of `RUN` at a time, the
    /// next run to whichever thread is free. A run, because the cells come
    /// sorted and a run is neighbours along a row, which share the ground's
    /// memories of the last column and tile; whichever is free, because a
    /// cell of land answers after one copy and a cell of sea after two, and
    /// a fixed share of ocean on one thread beside one of continent on
    /// another left the one working while the rest waited.
    fn read_seam_cells(&self, lap: super::planet::Lap, cells: &[usize], known: &mut [u8], progress: &dyn Fn(usize)) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        const RUN: usize = 24;
        if cells.is_empty() {
            return;
        }
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(cells.len().div_ceil(RUN));
        let (done, next) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let answers: Vec<Vec<(usize, bool)>> = std::thread::scope(|scope| {
            let (done, next) = (&done, &next);
            let reads: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(move || {
                        FINDING.with(|f| f.set(true));
                        let mut mine = Vec::new();
                        loop {
                            let from = next.fetch_add(RUN, Ordering::Relaxed);
                            if from >= cells.len() {
                                break;
                            }
                            for &cell in &cells[from..(from + RUN).min(cells.len())] {
                                mine.push((cell, self.seam_cell_is_land(lap, cell)));
                                done.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        FINDING.with(|f| f.set(false));
                        mine
                    })
                })
                .collect();
            // The asking thread counts while the others read, so a screen
            // waiting on the world sees the grid fill and not a still bar.
            while !reads.iter().all(|r| r.is_finished()) {
                progress(done.load(Ordering::Relaxed));
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            reads.into_iter().map(|r| r.join().expect("a seam thread panicked")).collect()
        });
        for (cell, land) in answers.into_iter().flatten() {
            known[cell] = if land { LAND } else { SEA };
        }
        progress(cells.len());
    }

    /// The search of the module note.
    ///
    /// **Coarse first, then exact round the path.** Reading every cell of
    /// the grid exactly -- two copies of some 55 000 columns -- took 15 s of
    /// `--profile quick` on a Small globe and 93 s on the Earth, and that was
    /// the whole wait for a new world. Now a sixteenth of the grid is read
    /// (`COARSE`), a path is laid through it with every cell near a coarse
    /// cell of land guessed as land, and then only the cells the path's
    /// openness rests on are read exactly; where one turns out land, the
    /// path is laid again and the new cells round it read, until a path
    /// rests on exact reads alone.
    ///
    /// Rejected, tried and measured in step 4 (`docs/world/sphere_plan.md`):
    /// **a deep-sea screen**, the coast spline's base (`coast_profile` of
    /// the continent and any ocean island) twelve blocks under the sea taken
    /// as sea without laying the ground. It halved the search and drew 66
    /// cells of land as sea on seed 1; on seed 2 a column it called deep
    /// stands at 81 -- the base is not the only term that lifts a column out
    /// of the sea. A screen that can miss land lays a seam beside an island.
    /// The coarse picture here may miss land too, but it only *steers*: the
    /// cells a path is kept on are always read exactly. Rejected too: **a
    /// coarser grid**. A cell of two degrees is 320 blocks of a Small globe,
    /// and the kilometre's margin grows by two of them; and on the Earth a
    /// degree is already 111 km.
    fn find_seam(&self) -> Seam {
        let Some(lap) = self.lap() else {
            return Seam::of(SeamPath::through(&[COLUMNS as i32 / 2; ROWS], 0));
        };
        let in_cap = |row: usize| grid_latitude(row).abs() >= POLAR_CAP.0;
        let cell = f64::from(lap.circumference()) / COLUMNS as f64;
        // The land is sampled at the middle of each cell, so a coast can
        // stand anywhere up to a cell nearer than its cell says, and an
        // islet smaller than a cell can lie between two samples: the reach
        // is a kilometre and two cells. Without them seed 1 drew land 950
        // blocks from its seam, and with one cell seed 1337 900.
        let clear = CLEAR_BLOCKS + 2.0 * cell;
        let reach = Reach { cell, clear, rows: (clear / cell).ceil().max(1.0) as i32 };
        let first = (0..ROWS).find(|&row| !in_cap(row)).unwrap_or(0);
        let last = (0..ROWS).rev().find(|&row| !in_cap(row)).unwrap_or(ROWS - 1);

        // **What is known exactly**, a cell at a time. The caps are ice
        // whatever the sea does, and never land the seam keeps from.
        let mut known = vec![UNKNOWN; ROWS * COLUMNS];
        for row in (0..ROWS).filter(|&row| in_cap(row)) {
            known[row * COLUMNS..(row + 1) * COLUMNS].fill(SEA);
        }
        // **The coarse picture**: one cell in `COARSE` each way, read
        // exactly, and every cell within `COARSE` of a coarse cell of land
        // guessed as land until it is read. It only steers the first path
        // away from the continents; no guess is ever kept.
        let middle = COARSE / 2;
        let coarse: Vec<usize> = (first..=last)
            .filter(|row| row % COARSE == middle)
            .flat_map(|row| (middle..COLUMNS).step_by(COARSE).map(move |column| row * COLUMNS + column))
            .collect();
        let total = coarse.len() as f64;
        super::making::report(super::making::Stage::Seam, 0.0);
        self.read_seam_cells(lap, &coarse, &mut known, &|done| {
            super::making::report(super::making::Stage::Seam, 0.6 * done as f64 / total)
        });
        let mut guess = vec![false; ROWS * COLUMNS];
        let spread = COARSE as i32;
        for &at in coarse.iter().filter(|&&at| known[at] == LAND) {
            let (row, column) = ((at / COLUMNS) as i32, (at % COLUMNS) as i32);
            for near in (row - spread).max(0)..=(row + spread).min(ROWS as i32 - 1) {
                for across in column - spread..=column + spread {
                    guess[near as usize * COLUMNS + across.rem_euclid(COLUMNS as i32) as usize] = true;
                }
            }
        }

        // **Lay a path through what is known and guessed, read exactly
        // every cell its openness rests on, and lay it again** until a path
        // rests on nothing but exact reads. The guess can only misplace the
        // path, never pass it over land: a path is kept only when every cell
        // within the reach of every cell it crosses was read, so it is as
        // open as the whole grid read exactly would have made it. Where it
        // still crosses land, the rest of the grid is read and the search is
        // the whole one's, so a strait is drowned only where the whole grid
        // has no way round.
        let mut rounds = 0u32;
        loop {
            rounds += 1;
            let land: Vec<bool> = known.iter().zip(&guess).map(|(&k, &g)| if k == UNKNOWN { g } else { k == LAND }).collect();
            let (path, drowned) = search_seam(&land, &reach, first, last);
            let mut needed = needed_round(&path, &reach, first, last, &known);
            if needed.is_empty() && drowned > 0 && known.contains(&UNKNOWN) {
                needed = (0..ROWS * COLUMNS).filter(|&at| known[at] == UNKNOWN).collect();
            }
            if needed.is_empty() {
                super::making::report(super::making::Stage::Seam, 1.0);
                // `PRIMITIVE_SEAM_TRACE=1`: how the search went, for the
                // measurements in `docs/world/sphere_plan.md` (step 6a).
                if std::env::var_os("PRIMITIVE_SEAM_TRACE").is_some() {
                    let read = known.iter().filter(|&&k| k != UNKNOWN).count() - (ROWS - (last - first + 1)) * COLUMNS;
                    println!("[seam] {rounds} rounds, {read} of {} cells read", (last - first + 1) * COLUMNS);
                }
                return Seam::of(SeamPath::through(&path, drowned));
            }
            // The bar's last two fifths: each round has half the room the
            // one before had, since how many rounds there will be is not
            // known until the last.
            let base = 0.6 + 0.4 * (1.0 - 0.5f64.powi(rounds as i32 - 1));
            let room = 0.4 * 0.5f64.powi(rounds as i32);
            let share = needed.len() as f64;
            self.read_seam_cells(lap, &needed, &mut known, &|done| {
                super::making::report(super::making::Stage::Seam, base + room * done as f64 / share)
            });
        }
    }
}

/// A cell of the grid not read yet, read as sea, and read as land.
const UNKNOWN: u8 = 0;
const SEA: u8 = 1;
const LAND: u8 = 2;

/// **One cell in this many each way is read before the first path is
/// laid** (`find_seam`): a sixteenth of the grid. See the measurements in
/// `docs/world/sphere_plan.md`, step 6a.
const COARSE: usize = 4;

fn grid_latitude(row: usize) -> f64 {
    90.0 - (row as f64 + 0.5) * 180.0 / ROWS as f64
}

fn grid_longitude(column: usize) -> f64 {
    -180.0 + (column as f64 + 0.5) * 360.0 / COLUMNS as f64
}

/// How far a cell's openness reaches: `clear` blocks, in grid rows and in
/// each row's own columns.
struct Reach {
    cell: f64,
    clear: f64,
    rows: i32,
}

impl Reach {
    /// The east-west reach, in columns of row `near`, of a cell `dr` rows
    /// away: along the parallel.
    fn columns(&self, near: usize, dr: i32) -> i32 {
        let across = (self.clear * self.clear - (f64::from(dr.abs().max(1) - 1) * self.cell).powi(2)).max(0.0).sqrt();
        let width = self.cell * grid_latitude(near).to_radians().cos().max(1.0e-3);
        ((across / width).ceil() as i32).clamp(1, COLUMNS as i32)
    }
}

/// **The cells not read yet that the path's openness rests on**: every cell
/// within the reach of every cell the path crosses or passes over between
/// two rows.
fn needed_round(path: &[i32], reach: &Reach, first: usize, last: usize, known: &[u8]) -> Vec<usize> {
    // The columns a row's crossing spans with the segments to the rows
    // either side of it.
    let span = |row: usize| -> (i32, i32) {
        let (mut lo, mut hi) = (path[row], path[row]);
        for other in [row.saturating_sub(1).max(first), (row + 1).min(last)] {
            lo = lo.min(path[other]);
            hi = hi.max(path[other]);
        }
        (lo, hi)
    };
    let mut needed = Vec::new();
    for near in first..=last {
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        let rows = (near as i32 - reach.rows).max(first as i32)..=(near as i32 + reach.rows).min(last as i32);
        for row in rows {
            let (from, to) = span(row as usize);
            let across = reach.columns(near, near as i32 - row);
            lo = lo.min(from - across);
            hi = hi.max(to + across);
        }
        let columns = if hi - lo + 1 >= COLUMNS as i32 { 0..=COLUMNS as i32 - 1 } else { lo..=hi };
        needed.extend(columns.map(|column| near * COLUMNS + column.rem_euclid(COLUMNS as i32) as usize).filter(|&at| known[at] == UNKNOWN));
    }
    needed.sort_unstable();
    needed.dedup();
    needed
}

/// **The shortest path from the first row out of the northern cap to the
/// last before the southern** through the cells `land` leaves open: the
/// unwrapped column of every row of the grid, and how many closed cells it
/// had to cross.
fn search_seam(land: &[bool], reach: &Reach, first: usize, last: usize) -> (Vec<i32>, u32) {
    let in_cap = |row: usize| grid_latitude(row).abs() >= POLAR_CAP.0;
    let cell = reach.cell;
    // Open: no land within `clear`, through a running count of land along
    // each row (closed round it).
    let mut counts = vec![0u32; ROWS * (COLUMNS + 1)];
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            counts[row * (COLUMNS + 1) + column + 1] = counts[row * (COLUMNS + 1) + column] + u32::from(land[row * COLUMNS + column]);
        }
    }
    // Land in columns `from ..= to` of `row`, closed round the row.
    let land_between = |row: usize, from: i32, to: i32| -> bool {
        if to - from + 1 >= COLUMNS as i32 {
            return counts[row * (COLUMNS + 1) + COLUMNS] > 0;
        }
        let (from, to) = (from.rem_euclid(COLUMNS as i32) as usize, to.rem_euclid(COLUMNS as i32) as usize);
        let base = row * (COLUMNS + 1);
        if from <= to {
            counts[base + to + 1] - counts[base + from] > 0
        } else {
            counts[base + COLUMNS] - counts[base + from] + counts[base + to + 1] > 0
        }
    };
    let mut open = vec![false; ROWS * COLUMNS];
    for row in 0..ROWS {
        if in_cap(row) {
            open[row * COLUMNS..(row + 1) * COLUMNS].fill(true);
            continue;
        }
        for column in 0..COLUMNS {
            open[row * COLUMNS + column] = (-reach.rows..=reach.rows).all(|dr| {
                let near = row as i32 + dr;
                if near < 0 || near >= ROWS as i32 {
                    return true;
                }
                let across = reach.columns(near as usize, dr);
                !land_between(near as usize, column as i32 - across, column as i32 + across)
            });
        }
    }
    let closed_in = |row: usize, from: i32, to: i32| -> u32 {
        (from.min(to)..=from.max(to)).filter(|&c| !open[row * COLUMNS + c.rem_euclid(COLUMNS as i32) as usize]).count() as u32
    };
    let mut cost = vec![f64::INFINITY; ROWS * COLUMNS];
    let mut from = vec![0i32; ROWS * COLUMNS];
    for column in 0..COLUMNS {
        cost[first * COLUMNS + column] = CLOSED * f64::from(closed_in(first, column as i32, column as i32));
    }
    for row in first + 1..=last {
        let width = cell * grid_latitude(row).to_radians().cos();
        for column in 0..COLUMNS as i32 {
            let mut best = (f64::INFINITY, 0);
            for lean in -MAX_LEAN..=MAX_LEAN {
                let before = column - lean;
                let was = cost[(row - 1) * COLUMNS + before.rem_euclid(COLUMNS as i32) as usize];
                if !was.is_finite() {
                    continue;
                }
                // Both rows' cells between the two crossings: the segment's
                // own ground, the one row's half and the other's.
                let closed = closed_in(row - 1, before, column) + closed_in(row, before, column)
                    - u32::from(!open[(row - 1) * COLUMNS + before.rem_euclid(COLUMNS as i32) as usize]);
                let step = (cell * cell + (f64::from(lean) * width).powi(2)).sqrt() + CLOSED * f64::from(closed);
                if was + step < best.0 {
                    best = (was + step, before);
                }
            }
            cost[row * COLUMNS + column as usize] = best.0;
            from[row * COLUMNS + column as usize] = best.1;
        }
    }
    let (mut column, total) = (0..COLUMNS)
        .map(|c| (c as i32, cost[last * COLUMNS + c]))
        .fold((0, f64::INFINITY), |best, (c, v)| if v < best.1 { (c, v) } else { best });
    let drowned = (total / CLOSED).floor() as u32;
    // Back from the south, unwrapped as it goes.
    let mut unwrapped = vec![0; ROWS];
    let mut at = column;
    for row in (first..=last).rev() {
        unwrapped[row] = at;
        if row > first {
            let before = from[row * COLUMNS + column.rem_euclid(COLUMNS as i32) as usize];
            at += before - column;
            column = before;
        }
    }
    let (north, south) = (unwrapped[first], unwrapped[last]);
    unwrapped[..first].fill(north);
    unwrapped[last + 1..].fill(south);
    (unwrapped, drowned)
}
