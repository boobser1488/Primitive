//! **The honeycomb**: the planet as a thousand cells, the way RimWorld lays
//! out the world a colony is founded on -- each cell one ground, picked
//! whole.
//!
//! ## The grid
//!
//! An icosahedron, each face cut into `FREQUENCY` squared triangles and its
//! corners pushed out onto the sphere; the cells are the *dual* of that --
//! one round every corner, its edges the perpendicular bisectors of the
//! triangles' edges. That is `10 f^2 + 2` cells: twelve pentagons, where the
//! icosahedron's own corners were, and hexagons everywhere else. RimWorld's
//! globe has the same twelve, for the same reason -- no sphere can be tiled
//! by hexagons alone -- and nobody playing it has ever found one.
//!
//! A cell's corners are the *circumcentres* of the triangles round it, not
//! their centroids. With circumcentres a cell is exactly the set of places
//! nearer its centre than any other (its Voronoi cell), so "which cell is
//! this place in" is "which centre is nearest" -- `Geodesic::nearest` --
//! and what is drawn and what is hit are one shape. Centroids look the same
//! and are wrong by a hair along every edge, which is the hair a tap on a
//! seam falls through.
//!
//! **A thousand and two cells** (`FREQUENCY` ten): about six and a half
//! degrees across, five hundred facing the eye, each the size of a
//! fingertip on a phone held at arm's length with the whole planet on it.
//! Three were weighed. Two hundred and fifty-two (frequency five) is a
//! choice between continents, and a continent is not a place to wake up;
//! four thousand (twenty) is the overview's own resolution again, which is
//! the pixel globe with hexagons for pixels and a thumb that cannot hit one.
//! A thousand is what RimWorld's world feels like at its smaller settings: a
//! choice between countries -- this coast or that one, the forest's edge or
//! its middle.
//!
//! ## What a cell is
//!
//! Each overview cell belongs to the hexagon its centre falls in
//! (`Geodesic::cell_hex`, worked out once). A hexagon is land if two-fifths
//! of its cells are -- a coast cell is offered rather than drowned, since
//! a coast is the best place there is to land -- and its ground is the
//! commonest of that side's biomes. Its colour is the mean of those cells'
//! colours in the overview's own palette, so the honeycomb is the same
//! planet as the pixels, averaged; its climate and height are their means.

use super::draw::{self, dot, mix, normalise, Corner};
use super::{biome_colour, on_sphere, smooth, to_eye, Disc, Light, Orbit, Painter, Rect, View, COLUMNS, ROWS, UNFORMED};
use primitive_shared::worldgen::{Biome, PlanetCell};

/// How finely the icosahedron's faces are cut: see the module's head.
pub const FREQUENCY: usize = 10;

/// How many cells that is.
pub const CELLS: usize = 10 * FREQUENCY * FREQUENCY + 2;

/// The bins of latitude and longitude a nearest-centre walk starts from.
const BIN_ROWS: usize = 45;
const BIN_COLUMNS: usize = 90;

/// How far in from its edges a cell is drawn: the seam between two cells
/// is the dark of the disc showing through, a tenth of a cell wide.
const SHRINK: f32 = 0.90;

/// The seams' dark.
const SEAM: [f32; 4] = [0.006, 0.007, 0.010, 1.0];

/// The ring round the cell under the pointer, and round the one picked:
/// white for "this one?", gold for "this one".
const HOVER_EDGE: [f32; 4] = [0.95, 0.95, 0.92, 0.85];
const PICK_EDGE: [f32; 4] = [1.0, 0.72, 0.18, 1.0];

/// How much lighter the cell under the pointer is drawn.
const HOVER_LIFT: f32 = 0.25;

/// The geodesic grid, made once.
pub struct Geodesic {
    /// Each cell's middle, a unit vector in `on_sphere`'s frame.
    pub centres: Vec<[f32; 3]>,
    /// Each cell's corners in order round it, anticlockwise seen from
    /// outside the planet.
    pub corners: Vec<Vec<[f32; 3]>>,
    /// The cells that share an edge with each.
    pub neighbours: Vec<Vec<u16>>,
    /// The nearest cell to the middle of each bin, where a walk starts.
    bins: Vec<u16>,
    /// The hexagon each overview cell's centre is in.
    cell_hex: Vec<u16>,
    /// Each overview cell's centre, on the sphere.
    cell_dir: Vec<[f32; 3]>,
}

/// The grid, built the first time anything asks.
pub fn grid() -> &'static Geodesic {
    static GRID: std::sync::OnceLock<Geodesic> = std::sync::OnceLock::new();
    GRID.get_or_init(Geodesic::build)
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

fn dot64(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The centre of overview cell `index`, in degrees.
fn overview_place(index: usize) -> (f32, f32) {
    let (row, column) = (index / COLUMNS, index % COLUMNS);
    (90.0 - (row as f32 + 0.5) * 180.0 / ROWS as f32, -180.0 + (column as f32 + 0.5) * 360.0 / COLUMNS as f32)
}

impl Geodesic {
    fn build() -> Self {
        let t = (1.0 + 5f64.sqrt()) / 2.0;
        let raw: [[f64; 3]; 12] = [
            [-1.0, t, 0.0],
            [1.0, t, 0.0],
            [-1.0, -t, 0.0],
            [1.0, -t, 0.0],
            [0.0, -1.0, t],
            [0.0, 1.0, t],
            [0.0, -1.0, -t],
            [0.0, 1.0, -t],
            [t, 0.0, -1.0],
            [t, 0.0, 1.0],
            [-t, 0.0, -1.0],
            [-t, 0.0, 1.0],
        ];
        const FACES: [[usize; 3]; 20] = [
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ];
        // Turned so a pentagon stands on each pole: the ice caps are then
        // one cell each, ringed, rather than the seam of two faces running
        // through the place every player looks at first to ask "is that
        // the edge of the world".
        let first = unit(raw[0]);
        let up = [0.0, 1.0, 0.0];
        let axis = unit(cross(first, up));
        let angle = dot64(first, up).clamp(-1.0, 1.0).acos();
        let (s, c) = angle.sin_cos();
        let turn = |v: [f64; 3]| {
            let k = cross(axis, v);
            let d = dot64(axis, v) * (1.0 - c);
            unit([v[0] * c + k[0] * s + axis[0] * d, v[1] * c + k[1] * s + axis[1] * d, v[2] * c + k[2] * s + axis[2] * d])
        };
        let ico: Vec<[f64; 3]> = raw.iter().map(|&v| turn(unit(v))).collect();

        let n = FREQUENCY;
        let mut points: Vec<[f64; 3]> = Vec::with_capacity(CELLS);
        let mut index = std::collections::HashMap::new();
        let mut triangles: Vec<[usize; 3]> = Vec::with_capacity(20 * n * n);
        for face in FACES {
            let (a, b, c) = (ico[face[0]], ico[face[1]], ico[face[2]]);
            let mut ids = vec![vec![0usize; n + 1]; n + 1];
            for (i, row) in ids.iter_mut().enumerate() {
                for (j, slot) in row.iter_mut().enumerate().take(n - i + 1) {
                    let k = (n - i - j) as f64;
                    let (i_, j_) = (i as f64, j as f64);
                    let p = unit([
                        a[0] * k + b[0] * i_ + c[0] * j_,
                        a[1] * k + b[1] * i_ + c[1] * j_,
                        a[2] * k + b[2] * i_ + c[2] * j_,
                    ]);
                    // A corner on an edge of two faces is made twice, from
                    // each; a micro-degree is far finer than the grid and far
                    // coarser than the arithmetic's disagreement.
                    let key = ((p[0] * 1e6).round() as i64, (p[1] * 1e6).round() as i64, (p[2] * 1e6).round() as i64);
                    *slot = *index.entry(key).or_insert_with(|| {
                        points.push(p);
                        points.len() - 1
                    });
                }
            }
            for i in 0..n {
                for j in 0..n - i {
                    triangles.push([ids[i][j], ids[i + 1][j], ids[i][j + 1]]);
                    if i + j + 1 < n {
                        triangles.push([ids[i + 1][j], ids[i + 1][j + 1], ids[i][j + 1]]);
                    }
                }
            }
        }
        assert_eq!(points.len(), CELLS, "a geodesic grid of frequency {n} has 10 n^2 + 2 corners");

        // Each triangle's circumcentre: the corner of the three cells round it.
        let circumcentres: Vec<[f64; 3]> = triangles
            .iter()
            .map(|&[a, b, c]| {
                let (pa, pb, pc) = (points[a], points[b], points[c]);
                let m = unit(cross([pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]], [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]]));
                let outward = [pa[0] + pb[0] + pc[0], pa[1] + pb[1] + pc[1], pa[2] + pb[2] + pc[2]];
                if dot64(m, outward) < 0.0 {
                    [-m[0], -m[1], -m[2]]
                } else {
                    m
                }
            })
            .collect();
        let mut around: Vec<Vec<usize>> = vec![Vec::new(); CELLS];
        let mut neighbours: Vec<Vec<u16>> = vec![Vec::new(); CELLS];
        for (t, tri) in triangles.iter().enumerate() {
            for k in 0..3 {
                around[tri[k]].push(t);
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                if !neighbours[a].contains(&(b as u16)) {
                    neighbours[a].push(b as u16);
                }
                if !neighbours[b].contains(&(a as u16)) {
                    neighbours[b].push(a as u16);
                }
            }
        }
        let corners: Vec<Vec<[f32; 3]>> = (0..CELLS)
            .map(|cell| {
                let centre = points[cell];
                let helper = if centre[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
                let u = unit(cross(centre, helper));
                let w = cross(centre, u);
                let mut ring: Vec<(f64, [f64; 3])> = around[cell]
                    .iter()
                    .map(|&t| {
                        let m = circumcentres[t];
                        (dot64(m, w).atan2(dot64(m, u)), m)
                    })
                    .collect();
                ring.sort_by(|a, b| a.0.total_cmp(&b.0));
                ring.into_iter().map(|(_, m)| [m[0] as f32, m[1] as f32, m[2] as f32]).collect()
            })
            .collect();
        let centres: Vec<[f32; 3]> = points.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();

        // Where each walk starts: the nearest centre to each bin's middle,
        // by asking all of them -- four million products, once.
        let bins: Vec<u16> = (0..BIN_ROWS * BIN_COLUMNS)
            .map(|b| {
                let latitude = 90.0 - ((b / BIN_COLUMNS) as f32 + 0.5) * 180.0 / BIN_ROWS as f32;
                let longitude = -180.0 + ((b % BIN_COLUMNS) as f32 + 0.5) * 360.0 / BIN_COLUMNS as f32;
                let p = on_sphere(latitude, longitude);
                (0..CELLS).max_by(|&x, &y| dot(centres[x], p).total_cmp(&dot(centres[y], p))).unwrap_or(0) as u16
            })
            .collect();
        let mut grid = Geodesic { centres, corners, neighbours, bins, cell_hex: Vec::new(), cell_dir: Vec::new() };
        grid.cell_dir = (0..COLUMNS * ROWS)
            .map(|i| {
                let (latitude, longitude) = overview_place(i);
                on_sphere(latitude, longitude)
            })
            .collect();
        grid.cell_hex = (0..COLUMNS * ROWS).map(|i| grid.nearest(grid.cell_dir[i]) as u16).collect();
        grid
    }

    /// **The cell a point of the sphere is in**: the centre nearest it,
    /// found by walking from the nearest centre to its bin's middle to
    /// whichever neighbour is nearer, until none is. On the triangulation
    /// the grid is cut from -- every triangle near-equilateral, so every
    /// one Delaunay -- that walk cannot stop anywhere but the nearest
    /// centre; a test holds it against asking all thousand.
    pub fn nearest(&self, p: [f32; 3]) -> usize {
        let latitude = p[1].clamp(-1.0, 1.0).asin().to_degrees();
        let longitude = p[0].atan2(p[2]).to_degrees();
        let row = (((90.0 - latitude) / 180.0 * BIN_ROWS as f32) as usize).min(BIN_ROWS - 1);
        let column = ((((longitude + 180.0) / 360.0).rem_euclid(1.0) * BIN_COLUMNS as f32) as usize).min(BIN_COLUMNS - 1);
        let mut best = self.bins[row * BIN_COLUMNS + column] as usize;
        let mut near = dot(self.centres[best], p);
        loop {
            let mut moved = false;
            for &next in &self.neighbours[best] {
                let d = dot(self.centres[next as usize], p);
                if d > near {
                    near = d;
                    best = next as usize;
                    moved = true;
                }
            }
            if !moved {
                return best;
            }
        }
    }

    /// The cell a place is in.
    pub fn cell_of(&self, latitude: f32, longitude: f32) -> usize {
        self.nearest(on_sphere(latitude, longitude))
    }

    /// A cell's middle, in degrees.
    pub fn place_of(&self, cell: usize) -> (f32, f32) {
        let p = self.centres[cell];
        (p[1].clamp(-1.0, 1.0).asin().to_degrees(), p[0].atan2(p[2]).to_degrees())
    }

    /// The cell's outline, `shrink` of the way out from its middle: each
    /// corner and, between two, the middle of the arc that joins them, so
    /// an edge drawn as two straight pieces follows the sphere to well
    /// under a pixel.
    fn outline(&self, cell: usize, shrink: f32) -> Vec<[f32; 3]> {
        let c = self.centres[cell];
        let corners = &self.corners[cell];
        let toward = |p: [f32; 3]| normalise(mix(c, p, shrink));
        let mut out = Vec::with_capacity(corners.len() * 2);
        for k in 0..corners.len() {
            let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
            out.push(toward(a));
            out.push(toward(normalise([a[0] + b[0], a[1] + b[1], a[2] + b[2]])));
        }
        out
    }
}

/// What a hexagon is, by the overview read so far.
#[derive(Debug, Clone, Copy, Default)]
pub struct HexSummary {
    /// Its colour before light: the mean of its commonest ground's cells.
    pub colour: Option<[f32; 3]>,
    /// What the panel says of it: its commonest ground, and the mean of
    /// that ground's climate and height. `None` before any of it is read.
    pub facts: Option<PlanetCell>,
    /// Where LAND puts the player: the centre of the overview cell of its
    /// commonest land nearest its middle. `None` for a hexagon of sea.
    pub place: Option<(f32, f32)>,
}

/// Every hexagon's summary from the overview's cells as drawn.
pub(super) fn summarise(cells: &[Option<PlanetCell>], drawn: &[Option<u32>]) -> Vec<HexSummary> {
    let g = grid();
    let drawn_cell = |i: usize| drawn[i].and_then(|source| cells[source as usize].as_ref());
    let mut total = vec![0u32; CELLS];
    let mut land = vec![0u32; CELLS];
    let mut kinds: Vec<Vec<(bool, Biome, u32)>> = vec![Vec::new(); CELLS];
    for i in 0..COLUMNS * ROWS {
        let Some(cell) = drawn_cell(i) else { continue };
        let h = g.cell_hex[i] as usize;
        total[h] += 1;
        land[h] += u32::from(cell.land);
        match kinds[h].iter_mut().find(|(l, b, _)| *l == cell.land && *b == cell.biome) {
            Some(kind) => kind.2 += 1,
            None => kinds[h].push((cell.land, cell.biome, 1)),
        }
    }
    // The side and the ground each hexagon is drawn as. `max_by_key` keeps
    // the last of equals; reversed, the first seen wins a tie, which is the
    // northernmost-westernmost, so a tie is broken the same every time.
    let chosen: Vec<Option<(bool, Biome)>> = (0..CELLS)
        .map(|h| {
            if total[h] == 0 {
                return None;
            }
            let is_land = land[h] > 0 && land[h] * 5 >= total[h] * 2;
            kinds[h].iter().rev().filter(|(l, _, _)| *l == is_land).max_by_key(|(_, _, n)| *n).map(|&(l, b, _)| (l, b))
        })
        .collect();
    #[derive(Clone, Copy, Default)]
    struct Sum {
        colour: [f32; 3],
        temperature: f32,
        rainfall: f32,
        height: f64,
        count: u32,
        nearest: Option<(f32, usize)>,
    }
    let mut sums = vec![Sum::default(); CELLS];
    for i in 0..COLUMNS * ROWS {
        let Some(cell) = drawn_cell(i) else { continue };
        let h = g.cell_hex[i] as usize;
        if chosen[h] != Some((cell.land, cell.biome)) {
            continue;
        }
        let s = &mut sums[h];
        for (sum, value) in s.colour.iter_mut().zip(biome_colour(cell)) {
            *sum += value;
        }
        s.temperature += cell.temperature;
        s.rainfall += cell.rainfall;
        s.height += f64::from(cell.height);
        s.count += 1;
        let near = dot(g.cell_dir[i], g.centres[h]);
        if s.nearest.is_none_or(|(d, _)| near > d) {
            s.nearest = Some((near, i));
        }
    }
    (0..CELLS)
        .map(|h| {
            let (Some((is_land, biome)), s) = (chosen[h], sums[h]) else {
                return HexSummary::default();
            };
            let n = s.count.max(1) as f32;
            let (latitude, longitude) = g.place_of(h);
            HexSummary {
                colour: Some(s.colour.map(|c| c / n)),
                facts: Some(PlanetCell {
                    latitude,
                    longitude,
                    height: (s.height / f64::from(s.count.max(1))).round() as i32,
                    land: is_land,
                    biome,
                    temperature: s.temperature / n,
                    rainfall: s.rainfall / n,
                    rocky: false,
                }),
                place: if is_land { s.nearest.map(|(_, i)| overview_place(i)) } else { None },
            }
        })
        .collect()
}

/// The honeycomb in `area`.
pub(super) fn paint(p: &mut Painter, orbit: &Orbit, view: View, clock: f32, area: Rect, disc: Disc, light: Light) {
    let g = grid();
    let s = smooth::sun(orbit, view, light, clock);
    // The seams: the whole disc in their dark, the cells laid over it a
    // little smaller than they are.
    draw::fill_disc(p, disc, 1.0, SEAM, area);
    let hovered = orbit.hovered_hex();
    let picked = orbit.picked_hex();
    for h in 0..CELLS {
        let centre = to_eye(view, g.centres[h]);
        // A cell is six and a half degrees across: one whose middle is
        // further behind the rim than that has nothing in front of it.
        if centre[2] < -0.15 {
            continue;
        }
        let ring: Vec<[f32; 3]> = g.outline(h, SHRINK).into_iter().map(|q| to_eye(view, q)).collect();
        if ring.iter().all(|e| e[2] <= 0.0) {
            continue;
        }
        let summary = orbit.hexes.get(h).copied().unwrap_or_default();
        let base = summary.colour.unwrap_or(UNFORMED);
        let water = match summary.facts {
            Some(f) if f.land || f.biome == Biome::IceSheet => 0.0,
            _ => 1.0,
        };
        let lift = if Some(h) == hovered { HOVER_LIFT } else { 0.0 };
        let corner = |e: [f32; 3]| {
            let lit = smooth::shade(base, [e[0], e[1], e[2].max(0.0)], s, water, 0.5, 0.8);
            let k = mix(lit, [1.0, 1.0, 1.0], lift);
            Corner::new(draw::on_glass(disc, e), [k[0], k[1], k[2], 1.0])
        };
        let middle = corner(centre);
        // Two triangles of the fan at a time, as one quadrilateral: the
        // middle and three corners in a row, which is convex because the
        // outline is.
        let points: Vec<Corner> = ring.iter().map(|&e| corner(e)).collect();
        for k in (0..points.len()).step_by(2) {
            let (a, b, c) = (points[k], points[(k + 1) % points.len()], points[(k + 2) % points.len()]);
            draw::polygon(p, &[middle, a, b, c], area);
        }
    }
    // The rings, over every cell, so a neighbour drawn after cannot cover
    // half of one.
    let r = (area.width().min(area.height()) / 1.6).clamp(0.4, 1.2);
    for (cell, colour, width) in [(hovered, HOVER_EDGE, 0.0035 * r), (picked, PICK_EDGE, 0.0075 * r)] {
        let Some(h) = cell else { continue };
        let ring: Vec<[f32; 3]> = g.outline(h, 0.97).into_iter().map(|q| to_eye(view, q)).collect();
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            if a[2] <= 0.0 || b[2] <= 0.0 {
                continue;
            }
            draw::segment(p, draw::on_glass(disc, a), draw::on_glass(disc, b), width.max(0.003), colour, area);
        }
    }
    smooth::halo(p, disc, s, area);
}

#[cfg(test)]
#[path = "orbit_hex_tests.rs"]
mod tests;
