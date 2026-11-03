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
}

impl Seam {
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
/// degree grid of the overview's ground -- about a second in release on a
/// Small globe -- so a server asks once, and so does a test that draws a
/// hundred chunks of one globe.
type SeamKey = (super::WorldKey, (i32, i32));
static SEAMS: OnceLock<Mutex<HashMap<SeamKey, Arc<Seam>>>> = OnceLock::new();

thread_local! {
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

    /// The search of the module note.
    fn find_seam(&self) -> Seam {
        let Some(lap) = self.lap() else {
            return Seam { longitudes: vec![0.5; ROWS], drowned: 0 };
        };
        let latitude = |row: usize| 90.0 - (row as f64 + 0.5) * 180.0 / ROWS as f64;
        let longitude = |column: usize| -180.0 + (column as f64 + 0.5) * 360.0 / COLUMNS as f64;
        let in_cap = |row: usize| latitude(row).abs() >= POLAR_CAP.0;
        // The land, a band of rows a thread.
        let mut land = vec![false; ROWS * COLUMNS];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(ROWS);
        let band = ROWS.div_ceil(threads);
        std::thread::scope(|scope| {
            for (index, out) in land.chunks_mut(band * COLUMNS).enumerate() {
                scope.spawn(move || {
                    FINDING.with(|f| f.set(true));
                    for (at, slot) in out.iter_mut().enumerate() {
                        let row = index * band + at / COLUMNS;
                        if in_cap(row) {
                            continue;
                        }
                        let (px, pz) = self.column_at(lap, latitude(row), longitude(at % COLUMNS));
                        // **Both copies of the column** that a ring cut
                        // anywhere can draw: the one nearest home and the
                        // one a parallel away on the far side of it. The local
                        // fields are not the same in the two, and which one
                        // a chunk reads depends on the cut being found --
                        // judged in one copy only, seed 1337 drew a seam
                        // whose cut stood beside a hill of the other.
                        // The other copy is a *parallel* away, which is
                        // the same longitude (`drawn_column_of_longitude`).
                        let parallel = self.parallel_of(pz).round() as i32;
                        let other = if px > self.planet_origin.0 { px - parallel } else { px + parallel };
                        *slot = [px, other].into_iter().any(|px| self.ground_for_the_seam(px, pz));
                    }
                    FINDING.with(|f| f.set(false));
                });
            }
        });
        // Open: no land within `CLEAR_BLOCKS`, through a running count of
        // land along each row (closed round it).
        let cell = f64::from(lap.circumference()) / COLUMNS as f64;
        // The land is sampled at the middle of each cell, so a coast can
        // stand anywhere up to a cell nearer than its cell says, and an
        // islet smaller than a cell can lie between two samples: the reach
        // is a kilometre and two cells. Without them seed 1 drew land 950
        // blocks from its seam, and with one cell seed 1337 900.
        let clear = CLEAR_BLOCKS + 2.0 * cell;
        let reach_rows = (clear / cell).ceil().max(1.0) as i32;
        let mut counts = vec![0u32; ROWS * (COLUMNS + 1)];
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                counts[row * (COLUMNS + 1) + column + 1] =
                    counts[row * (COLUMNS + 1) + column] + u32::from(land[row * COLUMNS + column]);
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
                open[row * COLUMNS + column] = (-reach_rows..=reach_rows).all(|dr| {
                    let near = row as i32 + dr;
                    if near < 0 || near >= ROWS as i32 {
                        return true;
                    }
                    let near = near as usize;
                    // The east-west reach at that row, along its parallel.
                    let across = (clear * clear - (f64::from(dr.abs().max(1) - 1) * cell).powi(2)).max(0.0).sqrt();
                    let width = cell * latitude(near).to_radians().cos().max(1.0e-3);
                    let reach = ((across / width).ceil() as i32).clamp(1, COLUMNS as i32);
                    !land_between(near, column as i32 - reach, column as i32 + reach)
                });
            }
        }
        // The search, row by row from the first row out of the northern cap.
        let first = (0..ROWS).find(|&row| !in_cap(row)).unwrap_or(0);
        let last = (0..ROWS).rev().find(|&row| !in_cap(row)).unwrap_or(ROWS - 1);
        let closed_in = |row: usize, from: i32, to: i32| -> u32 {
            (from.min(to)..=from.max(to)).filter(|&c| !open[row * COLUMNS + c.rem_euclid(COLUMNS as i32) as usize]).count() as u32
        };
        let mut cost = vec![f64::INFINITY; ROWS * COLUMNS];
        let mut from = vec![0i32; ROWS * COLUMNS];
        for column in 0..COLUMNS {
            cost[first * COLUMNS + column] = CLOSED * f64::from(closed_in(first, column as i32, column as i32));
        }
        for row in first + 1..=last {
            let width = cell * latitude(row).to_radians().cos();
            for column in 0..COLUMNS as i32 {
                let mut best = (f64::INFINITY, 0);
                for lean in -MAX_LEAN..=MAX_LEAN {
                    let before = column - lean;
                    let was = cost[(row - 1) * COLUMNS + before.rem_euclid(COLUMNS as i32) as usize];
                    if !was.is_finite() {
                        continue;
                    }
                    // Both rows' cells between the two crossings: the
                    // segment's own ground, the one row's half and the
                    // other's.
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
        let mut unwrapped = vec![0.0; ROWS];
        let mut at = f64::from(column);
        for row in (first..=last).rev() {
            unwrapped[row] = (at + 0.5) / COLUMNS as f64;
            if row > first {
                let before = from[row * COLUMNS + column.rem_euclid(COLUMNS as i32) as usize];
                at += f64::from(before - column);
                column = before;
            }
        }
        let (north, south) = (unwrapped[first], unwrapped[last]);
        unwrapped[..first].fill(north);
        unwrapped[last + 1..].fill(south);
        Seam { longitudes: unwrapped, drowned }
    }
}
