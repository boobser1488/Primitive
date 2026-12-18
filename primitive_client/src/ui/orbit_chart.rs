//! **The old chart**: the planet as a globe a cartographer would have
//! drawn -- parchment, the lands in thin washes of their ground, the coasts
//! in ink, the seas hatched along the parallels, the mountains as little
//! peaks and a graticule over all of it.
//!
//! It is drawn from the same overview as the other styles and turns like
//! them, but it is not lit: a chart has no sun, only the darkening toward
//! the rim that says "ball" and the grain of the paper. Its ink lines are
//! the same width whatever the zoom -- a pen is a pen -- and its hatching
//! is along the parallels, not across the glass, so it turns with the
//! planet instead of sliding over it like a pattern on the window.
//!
//! **Its own drawing, not the journal's map.** The game's map is being
//! redrawn as a paper sketch at the same time as this, and the two should
//! read as one hand's work; but that map draws chunks a player has walked
//! and this a whole planet nobody has, and sharing a renderer would couple
//! a menu screen to the HUD's map. What they share is a look: parchment,
//! brown ink, hatching for water.
//!
//! The coasts are traced over the overview's cells by marching squares
//! (`coasts`): every two-by-two of cell centres is a case of which of them
//! are land, and each case a piece or two of line between the midpoints of
//! the edges where land meets sea. Traced once a batch of rows arrives and
//! kept as points of the sphere, so a frame only turns and draws them.
//!
//! ## The country drawn on it
//!
//! A cartographer fills a land with what is on it: little roofs for the
//! mountains, humps for the downs, trees for the woods -- firs where the
//! woods are cold, bare stems where they are dead -- tufts over a marsh,
//! stipple over sand, a slant hatching over open grass, low tufts over the
//! tundra and a crevasse over the ice (`Country`, `glyph`). Each one is
//! the overview's own biome, so a mark is a promise about the ground a
//! player would land on, and nothing is drawn that the world does not
//! have: no towns, no roads. The great rivers are drawn too, the same
//! lines the generator cuts (`rivers`), where the overview's grid can
//! draw them at all -- see `WorldGen::planet_great_river_rows` for why a
//! large planet has none on its chart.
//!
//! **A mark never crosses a line it should not** -- the owner's words were
//! "make sure they don't go past the lines and don't overlap", after the
//! first chart put its mountains on the shore. So every mark is laid out
//! once, on the sphere, when the rows arrive (`marks`), and kept only if
//! **every cell under it and one cell round that is land of its own
//! country**. One cell round, because a coast is traced between cell
//! *centres*: a piece of it lies in a square of four centres of which one
//! is sea, and every such square that reaches a mark has its four centres
//! inside that margin. So no coast passes within a mark, no mark spills
//! into the next country, and a country too small to hold one whole gets
//! none -- which is what a hand does with a scrap of wood too small to
//! draw a tree in. They stand on a staggered lattice whose spacing is
//! wider than a mark (`lattice_columns`), so two never touch; a mark is
//! the same size on the sphere at every latitude, and the lattice opens
//! out toward the poles instead of the marks shrinking. Turning the globe
//! only projects them, and a mark whose far edge reaches toward the rim is
//! left off whole rather than drawn bent round it.
//!
//! Rejected: **the journal map's ink stamps**, textured quads off
//! `map_sketch`'s sheet. They are drawn upright on the glass, so near the
//! rim a stamp stands out over the edge of a ball that has turned away
//! under it, and they would need the map's texture array bound on a menu
//! screen. Strokes on the sphere foreshorten with the ball and cost no
//! texture unit. Rejected: **marks placed per frame** on the glass, which
//! is cheaper to write and swims as the globe turns -- a lattice on the
//! glass slides over the land like a pattern on the window, which is the
//! hatching's lesson again.

use super::draw::{self, mix, smoothstep, srgb};
use super::{from_eye, noise3, to_eye, Disc, NameInk, Orbit, Painter, Rect, View, COLUMNS, ROWS};
use primitive_shared::worldgen::{Biome, PlanetCell};

/// Names on the chart: brown ink, outlined in the paper's own colour so a
/// name over a coast line is still read.
pub(super) const NAME_INK: NameInk = NameInk {
    outline: [0.78, 0.66, 0.42, 0.85],
    continent: [0.040, 0.016, 0.006],
    sea: [0.020, 0.040, 0.070],
    range: [0.070, 0.035, 0.012],
    country: [0.090, 0.025, 0.008],
};

/// The landing cross in red ink, on a paper edge.
pub(super) const MARK_EDGE: [f32; 4] = [0.80, 0.68, 0.45, 0.95];
pub(super) const MARK_INK: [f32; 4] = [0.42, 0.025, 0.012, 1.0];

/// The plate under the hint line, in the desk's brown.
pub(super) const PLATE: [f32; 4] = [0.035, 0.022, 0.012, 0.75];

/// How far a sea cell's reach to a coast is counted, in cells: past it the
/// sea is open and hatched sparsely.
const REACH_CAP: u8 = 8;

/// Corners of the parchment mesh down the screen.
const MESH_DOWN: usize = 80;

/// The parchment, the brown ink, and the wash of the sea, as chosen by eye.
fn paper() -> [f32; 3] {
    srgb(233, 216, 172)
}
fn ink() -> [f32; 3] {
    srgb(62, 40, 22)
}
fn sea_wash() -> [f32; 3] {
    srgb(150, 172, 168)
}

/// The desk the chart lies on.
pub(super) fn paint_desk(p: &mut Painter, area: Rect) {
    let k = srgb(36, 26, 18);
    p.quad(area, [k[0], k[1], k[2], 1.0]);
}

/// A piece of coast inside one square of four cells, from one edge's
/// middle to another's, in rows and columns.
type Piece = ((f32, f32), (f32, f32));

/// **The coasts and the sea's distance from them**, traced over the cells
/// as drawn: the pieces of coastline as pairs of points on the sphere, and
/// per cell how many cells of sea lie between it and land (nought on land,
/// `u8::MAX` for a cell not drawn yet).
pub(super) fn coasts(cells: &[Option<PlanetCell>], drawn: &[Option<u32>]) -> (Vec<[[f32; 3]; 2]>, Vec<u8>) {
    let land: Vec<Option<bool>> = (0..COLUMNS * ROWS)
        .map(|i| drawn[i].and_then(|source| cells[source as usize].as_ref()).map(|c| c.land))
        .collect();
    let is_land = |row: usize, column: usize| land[row * COLUMNS + column % COLUMNS].unwrap_or(false);
    // A point between cell centres, in rows and columns, on the sphere.
    let at = |row: f32, column: f32| {
        super::on_sphere(90.0 - (row + 0.5) * 180.0 / ROWS as f32, -180.0 + (column + 0.5) * 360.0 / COLUMNS as f32)
    };
    let mut lines = Vec::new();
    for row in 0..ROWS - 1 {
        for column in 0..COLUMNS {
            let (r, c) = (row as f32, column as f32);
            let case = (usize::from(is_land(row, column)) << 3)
                | (usize::from(is_land(row, column + 1)) << 2)
                | (usize::from(is_land(row + 1, column + 1)) << 1)
                | usize::from(is_land(row + 1, column));
            let top = (r, c + 0.5);
            let right = (r + 0.5, c + 1.0);
            let bottom = (r + 1.0, c + 0.5);
            let left = (r + 0.5, c);
            let pieces: &[Piece] = match case {
                1 | 14 => &[(left, bottom)],
                2 | 13 => &[(bottom, right)],
                3 | 12 => &[(left, right)],
                4 | 11 => &[(top, right)],
                // The two saddles: land on one diagonal, sea on the other.
                // Read as the land joined, which is what a strait one cell
                // wide looks like at this scale anyway.
                5 => &[(left, top), (bottom, right)],
                6 | 9 => &[(top, bottom)],
                7 | 8 => &[(left, top)],
                10 => &[(top, right), (left, bottom)],
                _ => &[],
            };
            for &(a, b) in pieces {
                lines.push([at(a.0, a.1), at(b.0, b.1)]);
            }
        }
    }
    // How far each sea cell is from land: a walk out from every land cell
    // at once, a cell a step, round the lap and not over the poles.
    let mut reach = vec![u8::MAX; COLUMNS * ROWS];
    let mut queue = std::collections::VecDeque::new();
    for (i, l) in land.iter().enumerate() {
        if *l == Some(true) {
            reach[i] = 0;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let next_reach = reach[i] + 1;
        if next_reach > REACH_CAP {
            continue;
        }
        let (row, column) = (i / COLUMNS, i % COLUMNS);
        let mut next = [None; 4];
        next[0] = Some(row * COLUMNS + (column + 1) % COLUMNS);
        next[1] = Some(row * COLUMNS + (column + COLUMNS - 1) % COLUMNS);
        next[2] = row.checked_sub(1).map(|r| r * COLUMNS + column);
        next[3] = (row + 1 < ROWS).then(|| (row + 1) * COLUMNS + column);
        for n in next.into_iter().flatten() {
            if land[n] == Some(false) && reach[n] == u8::MAX {
                reach[n] = next_reach;
                queue.push_back(n);
            }
        }
    }
    for (i, l) in land.iter().enumerate() {
        if *l == Some(false) && reach[i] == u8::MAX {
            reach[i] = REACH_CAP + 1;
        }
    }
    (lines, reach)
}

/// The chart in `area`.
pub(super) fn paint(p: &mut Painter, orbit: &Orbit, view: View, area: Rect, disc: Disc, names: &[Rect]) {
    let (paper, ink, sea) = (paper(), ink(), sea_wash());
    // The parchment, the lands washed on it in their own ground's colour,
    // the sea in a grey-green, all of it darkening toward the rim and
    // mottled like paper.
    draw::mesh(p, area, disc, MESH_DOWN, |e| {
        let n = from_eye(view, e);
        let latitude = n[1].clamp(-1.0, 1.0).asin().to_degrees();
        let longitude = n[0].atan2(n[2]).to_degrees();
        let (ground, water) = orbit.sample(latitude, longitude);
        let washed = mix(mix(paper, ground, 0.50), mix(paper, sea, 0.62), water);
        let grain = 0.94 + 0.10 * noise3([n[0] * 9.0, n[1] * 9.0, n[2] * 9.0]);
        let limb = 0.70 + 0.30 * e[2].max(0.0).sqrt();
        let k = washed.map(|c| c * grain * limb);
        ([k[0], k[1], k[2], 1.0], water)
    });
    // A pen is a pen: the same width at every zoom, thinner only in a
    // smaller picture (the panel's close look).
    let r = (area.width().min(area.height()) / 1.6).clamp(0.4, 1.2);
    let pen = |alpha: f32| [ink[0], ink[1], ink[2], alpha];
    // A line of the sphere from `a` to `b` (planet's frame), if both ends
    // face the eye; faded as it nears the rim, where it would crowd.
    let line = |p: &mut Painter, a: [f32; 3], b: [f32; 3], width: f32, alpha: f32| {
        let (ea, eb) = (to_eye(view, a), to_eye(view, b));
        let facing = ea[2].min(eb[2]);
        if facing <= 0.02 {
            return;
        }
        let fade = smoothstep(0.02, 0.30, facing);
        draw::segment(p, draw::on_glass(disc, ea), draw::on_glass(disc, eb), width, pen(alpha * fade), area);
    };

    // The graticule: every thirty degrees, the equator a little stronger.
    for k in -2..=2 {
        let latitude = k as f32 * 30.0;
        let alpha = if k == 0 { 0.55 } else { 0.32 };
        for step in 0..90 {
            let (a, b) = (step as f32 * 4.0 - 180.0, (step + 1) as f32 * 4.0 - 180.0);
            line(p, super::on_sphere(latitude, a), super::on_sphere(latitude, b), 0.0022 * r, alpha);
        }
    }
    for k in 0..12 {
        let longitude = k as f32 * 30.0 - 180.0;
        for step in 0..40 {
            let (a, b) = (step as f32 * 4.0 - 80.0, (step + 1) as f32 * 4.0 - 80.0);
            line(p, super::on_sphere(a, longitude), super::on_sphere(b, longitude), 0.0022 * r, 0.32);
        }
    }

    // The hatching: along every row of cells near a coast, every other row
    // out at sea -- the engraver's way of drawing water, denser where it
    // meets the land. The edges between columns are worked out once.
    let edges: Vec<(f32, f32)> =
        (0..=COLUMNS).map(|c| (-180.0 + c as f32 * 360.0 / COLUMNS as f32).to_radians().sin_cos()).collect();
    for row in 0..ROWS {
        let latitude = 90.0 - (row as f32 + 0.5) * 180.0 / ROWS as f32;
        if latitude.abs() > 78.0 {
            continue;
        }
        let (sl, cl) = latitude.to_radians().sin_cos();
        let point = |c: usize| [cl * edges[c].0, sl, cl * edges[c].1];
        for column in 0..COLUMNS {
            let reach = orbit.sea_reach[row * COLUMNS + column];
            if reach == 0 || reach == u8::MAX {
                continue;
            }
            let near = reach <= 2;
            if !near && row % 2 != 0 {
                continue;
            }
            // An engraver stops the hatching where the lettering goes: a
            // sea's name over its own ruled lines is a name in a fence.
            if !names.is_empty() {
                let (ea, eb) = (to_eye(view, point(column)), to_eye(view, point(column + 1)));
                if ea[2] > 0.0 && eb[2] > 0.0 {
                    let (a, b) = (draw::on_glass(disc, ea), draw::on_glass(disc, eb));
                    if names.iter().any(|n| segment_meets(*n, a, b)) {
                        continue;
                    }
                }
            }
            line(p, point(column), point(column + 1), 0.0026 * r, if near { 0.55 } else { 0.32 });
        }
    }

    // The coasts, in ink.
    for &[a, b] in &orbit.coast {
        line(p, a, b, 0.0050 * r, 0.92);
    }
    // The great rivers, a finer pen in an ink thinned with the sea's wash:
    // a river is drawn thinner than the coast it runs out to, as every
    // chart draws it, and in the water's colour, so a river running east
    // across a continent is not read as a parallel of the graticule.
    let water = mix(ink, sea, 0.45);
    for &[a, b] in &orbit.rivers {
        let (ea, eb) = (to_eye(view, a), to_eye(view, b));
        let facing = ea[2].min(eb[2]);
        if facing > 0.02 {
            let alpha = 0.85 * smoothstep(0.02, 0.30, facing);
            let (ga, gb) = (draw::on_glass(disc, ea), draw::on_glass(disc, eb));
            draw::segment(p, ga, gb, 0.0034 * r, [water[0], water[1], water[2], alpha], area);
        }
    }

    // The country: its marks, each kept whole or left off (`marks`), and
    // never under a name.
    paint_marks(p, orbit, view, area, disc, names, r);

    // The rim: a strong line and a fine one outside it, as a globe's
    // meridian ring is drawn.
    let k = ink;
    draw::ring(p, disc, (0.996, 1.010), 160, area, |_| ([k[0], k[1], k[2], 0.95], [k[0], k[1], k[2], 0.95]));
    draw::ring(p, disc, (1.028, 1.034), 160, area, |_| ([k[0], k[1], k[2], 0.7], [k[0], k[1], k[2], 0.7]));
}

/// **What a mark stands for**: one kind of country the overview knows,
/// read off its biome (`country_of`). The kinds a hand would tell apart on
/// a chart, not every biome: a birch wood and an oak wood are both trees
/// from orbit, and a beach is the coast's own line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Country {
    Peaks,
    Hills,
    Wood,
    Firs,
    DeadWood,
    Marsh,
    Sand,
    Grass,
    Tundra,
    Ice,
}

impl Country {
    /// How strong its ink is: the high ground and the woods are what a
    /// player plans round, the grass and the ice are the ground the rest
    /// stands on, drawn lightest so they are a texture and not a pattern --
    /// but each one still read at the whole planet's size: the first stipple
    /// and hatching, at four and six tenths, were there only for a
    /// magnifying glass beside the trees.
    fn ink(self) -> f32 {
        match self {
            Country::Peaks => 0.85,
            Country::Hills | Country::Wood | Country::Firs => 0.72,
            Country::DeadWood | Country::Marsh => 0.66,
            Country::Sand => 0.80,
            Country::Tundra => 0.66,
            Country::Grass | Country::Ice => 0.62,
        }
    }
}

/// The country a cell is drawn with, if any: sea, beach and river have no
/// mark of their own.
pub(super) fn country_of(cell: &PlanetCell) -> Option<Country> {
    Some(match cell.biome {
        Biome::Mountains | Biome::SnowyPeaks => Country::Peaks,
        Biome::Hills => Country::Hills,
        Biome::Forest | Biome::BirchForest => Country::Wood,
        Biome::Taiga => Country::Firs,
        Biome::DeadForest => Country::DeadWood,
        Biome::Swamp | Biome::Bog => Country::Marsh,
        Biome::Desert => Country::Sand,
        Biome::Plains | Biome::Steppe | Biome::Savanna => Country::Grass,
        Biome::Tundra => Country::Tundra,
        Biome::IceSheet => Country::Ice,
        Biome::Ocean | Biome::Beach | Biome::River => return None,
    })
}

/// One mark: its country, the point of the sphere it stands on, and its
/// strokes -- `count` pairs from `first` in `Marks::strokes`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Mark {
    pub country: Country,
    pub centre: [f32; 3],
    pub first: u32,
    pub count: u16,
}

/// Every mark on the planet at one spacing, with the strokes they share
/// one list of.
#[derive(Debug, Clone, Default)]
pub(super) struct Marks {
    pub list: Vec<Mark>,
    pub strokes: Vec<[[f32; 3]; 2]>,
}

impl Marks {
    pub fn strokes_of(&self, mark: &Mark) -> &[[[f32; 3]; 2]] {
        &self.strokes[mark.first as usize..mark.first as usize + mark.count as usize]
    }
}

/// The zoom at which the chart changes to its fine lattice: closer than
/// this the coarse marks would stand a finger apart, and the close look
/// in the panel would hold two of them.
pub(super) const FINE_FROM_ZOOM: f32 = 2.0;

/// How many marks stand round one row of the lattice, `spacing` cells
/// apart down the rows, at a latitude whose parallel is `cos` of the
/// equator's. A mark is `spacing` cells across on the sphere (less a
/// tenth for air), which is `spacing / cos` columns at that latitude, so
/// the row is cut into as many equal steps of at least that as fit round
/// it -- equal, so the step across the date line is the same as every
/// other and the last mark does not touch the first.
pub(super) fn lattice_columns(spacing: usize, cos: f32) -> usize {
    let step = (spacing as f32 / cos.max(1e-3)).ceil().max(spacing as f32);
    ((COLUMNS as f32 / step).floor() as usize).max(1)
}

/// A small stable roll for a lattice point: which tree, how far it leans.
fn roll(row: usize, i: usize, salt: u32) -> f32 {
    let mut h = (row as u32).wrapping_mul(0x9E37_79B1) ^ (i as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// **A mark's strokes**, in its own square: x east and y north, inside
/// nine tenths of a unit either way. Drawn in the journal map's manner
/// (`tools/textures/draw_map_sheets.py`): a mountain a roof with its shadow flank
/// hatched parallel to the lit one, a tree a crown on a stem, a tuft three
/// strokes from one root. `pick` is a roll for which of a few.
fn glyph(country: Country, pick: f32, out: &mut Vec<[(f32, f32); 2]>) {
    let poly = |points: &[(f32, f32)], out: &mut Vec<[(f32, f32); 2]>| {
        for pair in points.windows(2) {
            out.push([pair[0], pair[1]]);
        }
    };
    match country {
        Country::Peaks => {
            // A roof, and two strokes down its shadow side.
            let tall = 0.55 + 0.25 * pick;
            poly(&[(-0.85, -0.55), (0.0, tall), (0.85, -0.55)], out);
            for t in [0.35f32, 0.65] {
                let (x, y) = (0.85 * t, tall + (-0.55 - tall) * t);
                out.push([(x, y), (x - 0.22, y - 0.28 * (tall + 0.55) / 1.15)]);
            }
        }
        Country::Hills => {
            // A low hump with one stroke of shade.
            poly(&[(-0.85, -0.35), (-0.5, 0.0), (-0.15, 0.15), (0.2, 0.12), (0.55, -0.05), (0.85, -0.35)], out);
            out.push([(0.45, -0.12), (0.3, -0.35)]);
        }
        Country::Wood => {
            // Two crowns on their stems, one a little behind the other.
            for (x, y, r) in [(-0.42, 0.12, 0.30), (0.40, -0.05, 0.34)] {
                let ring: Vec<(f32, f32)> = (0..=7)
                    .map(|k| {
                        let a = k as f32 / 7.0 * std::f32::consts::TAU;
                        (x + r * a.cos(), y + 0.25 + r * a.sin())
                    })
                    .collect();
                poly(&ring, out);
                out.push([(x, y + 0.25 - r), (x, y - 0.5)]);
            }
        }
        Country::Firs => {
            for (x, y, h) in [(-0.45, 0.05, 0.80), (0.42, -0.08, 0.72)] {
                poly(&[(x - 0.26, y - 0.45), (x, y - 0.45 + h), (x + 0.26, y - 0.45), (x - 0.26, y - 0.45)], out);
                out.push([(x, y - 0.45), (x, y - 0.68)]);
            }
        }
        Country::DeadWood => {
            // A bare stem, forked.
            let lean = (pick - 0.5) * 0.2;
            out.push([(0.0, -0.65), (lean, 0.45)]);
            out.push([(lean * 0.4, -0.05), (-0.38, 0.32)]);
            out.push([(lean * 0.6, 0.12), (0.34, 0.50)]);
            out.push([(lean * 0.2, -0.30), (0.26, -0.08)]);
        }
        Country::Marsh => {
            // A tuft, and the water it stands in.
            for (dx, dy) in [(-0.38, 0.32), (0.0, 0.48), (0.38, 0.32)] {
                out.push([(0.0, -0.22), (dx, dy)]);
            }
            out.push([(-0.75, -0.42), (-0.2, -0.42)]);
            out.push([(0.15, -0.42), (0.75, -0.42)]);
            out.push([(-0.45, -0.68), (0.45, -0.68)]);
        }
        Country::Sand => {
            // Stipple: eight dots, one in each cell of a four-by-two grid
            // over the square, somewhere in it -- scattered, and never two
            // on one spot. (Laid on a spiral first, they read as rings.)
            let seed = (pick * 65_536.0) as usize;
            for k in 0..8 {
                let (gx, gy) = ((k % 4) as f32, (k / 4) as f32);
                let x = -0.8 + 0.4 * (gx + 0.15 + 0.7 * roll(seed, k, 11));
                let y = -0.6 + 0.6 * (gy + 0.15 + 0.7 * roll(seed, k, 12));
                out.push([(x - 0.07, y), (x + 0.07, y)]);
            }
        }
        Country::Grass => {
            // A slant hatching, three strokes, the middle one higher: the
            // sea is ruled along the parallels, so the land's lines lean.
            for (x, y) in [(-0.5, -0.1), (0.0, 0.12), (0.5, -0.12)] {
                out.push([(x - 0.13, y - 0.2), (x + 0.13, y + 0.2)]);
            }
        }
        Country::Tundra => {
            // A low tuft and two dots: grass that does not get tall.
            out.push([(-0.1, -0.2), (-0.35, 0.12)]);
            out.push([(-0.1, -0.2), (0.12, 0.15)]);
            for (x, y) in [(0.45, -0.3), (-0.55, -0.45)] {
                out.push([(x - 0.07, y), (x + 0.07, y)]);
            }
        }
        Country::Ice => {
            // A crevasse: a broken line across the ice.
            poly(&[(-0.8, -0.05), (-0.45, 0.18), (-0.1, -0.08), (0.2, 0.15)], out);
            out.push([(0.4, 0.0), (0.75, 0.2)]);
        }
    }
}

/// A point of the sphere, as fractional rows and columns of the overview:
/// a cell `r` spans rows `r .. r + 1`, its centre at `r + 0.5`.
pub(super) fn grid_of(p: [f32; 3]) -> (f32, f32) {
    let latitude = p[1].clamp(-1.0, 1.0).asin().to_degrees();
    let longitude = p[0].atan2(p[2]).to_degrees();
    ((90.0 - latitude) / 180.0 * ROWS as f32, (longitude + 180.0) / 360.0 * COLUMNS as f32)
}

/// What each cell of the grid is for the marks: its country and whether it
/// is land, or `None` (no mark's country, or not drawn yet).
pub(super) type MarkKey = Option<(Country, bool)>;

/// A cell a river runs beside (`wet`, from `rivers`) has none: a mark is
/// kept off a river's line as it is off a coast's, by the same margin.
pub(super) fn mark_keys(cells: &[Option<PlanetCell>], drawn: &[Option<u32>], wet: &[bool]) -> Vec<MarkKey> {
    (0..COLUMNS * ROWS)
        .map(|i| {
            if wet[i] {
                return None;
            }
            drawn[i].and_then(|source| cells[source as usize].as_ref()).and_then(|c| country_of(c).map(|k| (k, c.land)))
        })
        .collect()
}

/// **The great rivers, traced where they run**: the zero line of the
/// great rivers' field (`WorldGen::planet_great_river_rows`) by marching
/// squares, as the coasts are, in every square of four cell centres whose
/// land stands low enough for the river to be cut (`top` blocks over the
/// sea) and none of which is ice. A square with sea at a corner is the
/// river's mouth: its piece is cut where it meets the square's own coast
/// and the part on the land kept, so a river runs to the ink of the shore
/// and not past it. Answers the pieces, and per cell whether a river runs
/// in a square it is a corner of -- the cells marks keep off.
///
/// Only rows read as themselves are traced: a river through the forming
/// mosaic's blocks would be a river through somewhere that is not there.
pub(super) fn rivers(cells: &[Option<PlanetCell>], drawn: &[Option<u32>], field: &[f32], top: i32) -> (Vec<[[f32; 3]; 2]>, Vec<bool>) {
    let mut lines = Vec::new();
    let mut wet = vec![false; COLUMNS * ROWS];
    let own = |row: usize, column: usize| -> Option<(&PlanetCell, f32)> {
        let i = row * COLUMNS + column % COLUMNS;
        if drawn[i] != Some(i as u32) || field[i].is_nan() {
            return None;
        }
        cells[i].as_ref().map(|c| (c, field[i]))
    };
    let at = |row: f32, column: f32| {
        super::on_sphere(90.0 - (row + 0.5) * 180.0 / ROWS as f32, -180.0 + (column + 0.5) * 360.0 / COLUMNS as f32)
    };
    let low = primitive_shared::worldgen::SEA_LEVEL + top;
    for row in 0..ROWS - 1 {
        for column in 0..COLUMNS {
            // Corners round the square: top left, top right, bottom right,
            // bottom left -- as rows and columns.
            let spots = [(row, column), (row, column + 1), (row + 1, column + 1), (row + 1, column)];
            let Some(corners) = spots.iter().map(|&(r, c)| own(r, c)).collect::<Option<Vec<_>>>() else { continue };
            if corners.iter().any(|(c, _)| c.biome == Biome::IceSheet || (c.land && c.height >= low)) {
                continue;
            }
            let land: Vec<bool> = corners.iter().map(|(c, _)| c.land).collect();
            let lands = land.iter().filter(|l| **l).count();
            if lands < 2 {
                continue;
            }
            // Where the field crosses nought on each edge, and which edge.
            let place = |k: usize| (spots[k].0 as f32, spots[k].1 as f32);
            let mut crossings: Vec<((f32, f32), usize)> = Vec::new();
            for k in 0..4 {
                let (a, b) = (corners[k].1, corners[(k + 1) % 4].1);
                if (a < 0.0) != (b < 0.0) {
                    let t = a / (a - b);
                    let (pa, pb) = (place(k), place((k + 1) % 4));
                    crossings.push(((pa.0 + (pb.0 - pa.0) * t, pa.1 + (pb.1 - pa.1) * t), k));
                }
            }
            let pairs: &[(usize, usize)] = match crossings.len() {
                2 => &[(0, 1)],
                4 => &[(0, 1), (2, 3)],
                _ => continue,
            };
            let edge_land = |k: usize| land[k] && land[(k + 1) % 4];
            for &(i, j) in pairs {
                let ((a, ka), (b, kb)) = (crossings[i], crossings[j]);
                let piece = if lands == 4 {
                    Some((a, b))
                } else {
                    // The mouth: from the end between two land corners to
                    // where the piece meets this square's coast.
                    match (edge_land(ka), edge_land(kb)) {
                        (true, false) => Some((a, mouth(a, b, &land, (row as f32, column as f32)))),
                        (false, true) => Some((b, mouth(b, a, &land, (row as f32, column as f32)))),
                        _ => None,
                    }
                };
                if let Some((a, b)) = piece {
                    lines.push([at(a.0, a.1), at(b.0, b.1)]);
                    for &(r, c) in &spots {
                        wet[r * COLUMNS + c % COLUMNS] = true;
                    }
                }
            }
        }
    }
    (lines, wet)
}

/// Where a river's piece from `from` (on the land) toward `to` meets the
/// coast traced in the same square -- whose corners' land is `land` (top
/// left, top right, bottom right, bottom left) and whose top left centre
/// is `origin` -- pulled a tenth of the piece back onto the land, so the
/// river meets the shore's ink rather than piercing it.
fn mouth(from: (f32, f32), to: (f32, f32), land: &[bool], origin: (f32, f32)) -> (f32, f32) {
    let (r, c) = origin;
    let mids = [(r, c + 0.5), (r + 0.5, c + 1.0), (r + 1.0, c + 0.5), (r + 0.5, c)];
    // The coast's pieces in this square join the middles of the edges whose
    // two corners differ, two by two -- as `coasts` draws them, near enough
    // for a river's end.
    let across: Vec<(f32, f32)> = (0..4).filter(|&k| land[k] != land[(k + 1) % 4]).map(|k| mids[k]).collect();
    let mut best: Option<f32> = None;
    for pair in across.chunks(2) {
        if let [p, q] = pair {
            if let Some(t) = crossing(from, to, *p, *q) {
                best = Some(best.map_or(t, |b: f32| b.min(t)));
            }
        }
    }
    let t = (best.unwrap_or(1.0) - 0.1).max(0.0);
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
}

/// How far along `a`..`b` it meets `p`..`q`, if it does.
fn crossing(a: (f32, f32), b: (f32, f32), p: (f32, f32), q: (f32, f32)) -> Option<f32> {
    let (d, e) = ((b.0 - a.0, b.1 - a.1), (q.0 - p.0, q.1 - p.1));
    let den = d.0 * e.1 - d.1 * e.0;
    if den.abs() < 1e-9 {
        return None;
    }
    let w = (p.0 - a.0, p.1 - a.1);
    let t = (w.0 * e.1 - w.1 * e.0) / den;
    let u = (w.0 * d.1 - w.1 * d.0) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

/// **The marks of the planet as drawn so far, `spacing` cells apart**, and
/// then -- in the countries too small for one -- marks of half the size
/// wherever one stands whole and touches no cell a mark already has. See
/// the module's head for the rule a mark is kept by (`stands_whole`).
///
/// The half-size fill is why a range two cells wide still has its roofs:
/// the first chart had a peak on every cell of mountain whatever stood
/// round it, and this one, held to the rule alone, drew none of the small
/// ranges at all. It does not fill the grass, the tundra or the ice, which
/// are left a third bare on purpose.
pub(super) fn marks(key: &[MarkKey], spacing: usize) -> Marks {
    let spacing = spacing.max(1);
    let mut out = Marks::default();
    let mut taken = vec![false; COLUMNS * ROWS];
    let mut local: Vec<[(f32, f32); 2]> = Vec::new();
    for (lattice_row, row) in (0..ROWS).step_by(spacing).enumerate() {
        let middle = row as f32 + spacing as f32 * 0.5;
        let cos = (90.0 - middle * 180.0 / ROWS as f32).to_radians().cos();
        if cos < 0.1 {
            continue;
        }
        let n = lattice_columns(spacing, cos);
        let step = COLUMNS as f32 / n as f32;
        let stagger = if lattice_row % 2 == 1 { 0.5 } else { 0.0 };
        for i in 0..n {
            // A little off the lattice, never enough to reach the next one:
            // a twenty-fifth of a step either way, and the air between two
            // marks is a tenth.
            let jitter_c = (roll(row, i, 1) - 0.5) * 0.08 * step;
            let jitter_r = (roll(row, i, 2) - 0.5) * 0.08 * spacing as f32;
            let at = (middle + jitter_r, (i as f32 + stagger) * step + jitter_c);
            // The lightest ground is drawn a lattice point in three left
            // bare, so open grass reads as grass and not as cloth.
            let sparse = roll(row, i, 3) < 0.34;
            try_mark(key, at, spacing as f32, roll(row, i, 4), sparse, false, &mut taken, &mut local, &mut out);
        }
    }
    if spacing > 1 {
        for row in 1..ROWS - 1 {
            let cos = (90.0 - (row as f32 + 0.5) * 180.0 / ROWS as f32).to_radians().cos();
            if cos < 0.1 {
                continue;
            }
            let n = lattice_columns(1, cos);
            let step = COLUMNS as f32 / n as f32;
            for i in 0..n {
                let at = (row as f32 + 0.5, (i as f32 + 0.5) * step);
                try_mark(key, at, 1.0, roll(row, i, 5), true, true, &mut taken, &mut local, &mut out);
            }
        }
    }
    out
}

/// One mark at `(row, column)` (fractional, of the overview), `size` cells
/// across, if its country has one and it stands whole. `sparse` leaves the
/// light grounds bare; `fill` (a pass that must not overlap what is there)
/// leaves them bare always and refuses a cell another mark has.
#[allow(clippy::too_many_arguments)]
fn try_mark(
    key: &[MarkKey],
    (r, column): (f32, f32),
    size: f32,
    pick: f32,
    sparse: bool,
    fill: bool,
    taken: &mut [bool],
    local: &mut Vec<[(f32, f32); 2]>,
    out: &mut Marks,
) {
    let at_row = (r.floor() as usize).min(ROWS - 1);
    let Some((country, land)) = key[index_of(at_row as i32, column.floor() as i32)] else { return };
    let light = matches!(country, Country::Grass | Country::Ice | Country::Tundra);
    if light && (sparse || fill) {
        return;
    }
    let cell_arc = std::f32::consts::PI / ROWS as f32;
    let (lat, lon) = ((90.0 - r * 180.0 / ROWS as f32).to_radians(), (-180.0 + column * 360.0 / COLUMNS as f32).to_radians());
    let centre = [lat.cos() * lon.sin(), lat.sin(), lat.cos() * lon.cos()];
    let east = [lon.cos(), 0.0, -lon.sin()];
    let north = [-lat.sin() * lon.sin(), lat.cos(), -lat.sin() * lon.cos()];
    // Half a mark is half its size, in arc: the same size on the sphere at
    // every latitude.
    let half = 0.5 * size * cell_arc;
    local.clear();
    glyph(country, pick, local);
    let place = |(x, y): (f32, f32)| {
        draw::normalise([
            centre[0] + (east[0] * x + north[0] * y) * half,
            centre[1] + (east[1] * x + north[1] * y) * half,
            centre[2] + (east[2] * x + north[2] * y) * half,
        ])
    };
    let strokes: Vec<[[f32; 3]; 2]> = local.iter().map(|&[a, b]| [place(a), place(b)]).collect();
    if !stands_whole(key, &strokes, column, (country, land)) {
        return;
    }
    let (rows, columns) = cells_of(&strokes, column);
    // A small mark keeps a cell clear of every other, so the fill stays in
    // the countries the lattice missed and does not crowd in between the
    // big marks of a wood -- two sizes of tree side by side read as two
    // woods.
    if fill && (rows.start() - 1..=rows.end() + 1).any(|rr| (columns.start() - 1..=columns.end() + 1).any(|cc| taken[index_of(rr, cc)])) {
        return;
    }
    for rr in rows {
        for cc in columns.clone() {
            taken[index_of(rr, cc)] = true;
        }
    }
    out.list.push(Mark { country, centre, first: out.strokes.len() as u32, count: strokes.len() as u16 });
    out.strokes.extend(strokes);
}

/// The rows and columns a mark's strokes reach, as `(r0, r1, c0, c1)`, the
/// columns reckoned from `column` so a mark astride the date line is
/// measured as one piece.
pub(super) fn reach_of(strokes: &[[[f32; 3]; 2]], column: f32) -> (f32, f32, f32, f32) {
    let (mut r0, mut r1, mut c0, mut c1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in strokes.iter().flatten() {
        let (r, c) = grid_of(*p);
        let c = column + (c - column + COLUMNS as f32 * 1.5).rem_euclid(COLUMNS as f32) - COLUMNS as f32 * 0.5;
        r0 = r0.min(r);
        r1 = r1.max(r);
        c0 = c0.min(c);
        c1 = c1.max(c);
    }
    (r0, r1, c0, c1)
}

/// The cells a mark's strokes reach, as rows and columns (the columns
/// unwrapped from `column`, so they may run past either end).
fn cells_of(strokes: &[[[f32; 3]; 2]], column: f32) -> (std::ops::RangeInclusive<i32>, std::ops::RangeInclusive<i32>) {
    let (r0, r1, c0, c1) = reach_of(strokes, column);
    (r0.floor() as i32..=r1.floor() as i32, c0.floor() as i32..=c1.floor() as i32)
}

fn index_of(row: i32, column: i32) -> usize {
    row as usize * COLUMNS + column.rem_euclid(COLUMNS as i32) as usize
}

/// **Whether a mark stands whole in its country**: every cell its strokes
/// reach is of its own country, and every cell one round those is on the
/// same side of the coast (land, or sea ice). The first keeps it inside
/// its region; the second off every coast, since a piece of coast lies in
/// a square of four cell centres one of which is sea, and every square
/// that reaches the mark has its centres among those cells.
fn stands_whole(key: &[MarkKey], strokes: &[[[f32; 3]; 2]], column: f32, own: (Country, bool)) -> bool {
    let (rows, columns) = cells_of(strokes, column);
    if *rows.start() < 1 || *rows.end() + 1 >= ROWS as i32 {
        return false;
    }
    let under = rows.clone().all(|r| columns.clone().all(|c| key[index_of(r, c)] == Some(own)));
    under
        && (rows.start() - 1..=rows.end() + 1)
            .all(|r| (columns.start() - 1..=columns.end() + 1).all(|c| key[index_of(r, c)].is_some_and(|k| k.1 == own.1)))
}

/// Whether a stroke from `a` to `b` on the glass meets a rectangle
/// (Liang-Barsky): a mark under a name, a hatching line through one, a
/// coast under a name.
pub(super) fn segment_meets(rect: Rect, a: (f32, f32), b: (f32, f32)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (q, r) in [(-dx, a.0 - rect.x0), (dx, rect.x1 - a.0), (-dy, a.1 - rect.y0), (dy, rect.y1 - a.1)] {
        if q == 0.0 {
            if r < 0.0 {
                return false;
            }
            continue;
        }
        let t = r / q;
        if q < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// How far a mark's strokes must all face the eye to be drawn: a mark is
/// left off whole short of the rim rather than drawn bent round it.
pub(super) const MARK_FACING: f32 = 0.12;

/// The marks for a view: the fine lattice when it is close.
pub(super) fn marks_for(orbit: &Orbit, view: View) -> &Marks {
    if view.zoom >= FINE_FROM_ZOOM {
        &orbit.marks_fine
    } else {
        &orbit.marks
    }
}

/// A mark as it lands on the glass this frame: its strokes there, or
/// `None` if any end of them is too near the rim or behind it.
pub(super) fn mark_on_glass(marks: &Marks, mark: &Mark, view: View, disc: Disc, out: &mut Vec<[(f32, f32); 2]>) -> Option<f32> {
    let e = to_eye(view, mark.centre);
    if e[2] < MARK_FACING {
        return None;
    }
    out.clear();
    for &[a, b] in marks.strokes_of(mark) {
        let (ea, eb) = (to_eye(view, a), to_eye(view, b));
        if ea[2] < MARK_FACING || eb[2] < MARK_FACING {
            return None;
        }
        out.push([draw::on_glass(disc, ea), draw::on_glass(disc, eb)]);
    }
    Some(e[2])
}

/// The marks facing the eye, each whole, none under a name. Faded toward
/// the rim, as the coasts are.
fn paint_marks(p: &mut Painter, orbit: &Orbit, view: View, area: Rect, disc: Disc, names: &[Rect], r: f32) {
    let ink = ink();
    let marks = marks_for(orbit, view);
    let width = 0.0030 * r;
    let mut glass: Vec<[(f32, f32); 2]> = Vec::with_capacity(16);
    for mark in &marks.list {
        let Some(facing) = mark_on_glass(marks, mark, view, disc, &mut glass) else { continue };
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &[a, b] in &glass {
            x0 = x0.min(a.0.min(b.0));
            x1 = x1.max(a.0.max(b.0));
            y0 = y0.min(a.1.min(b.1));
            y1 = y1.max(a.1.max(b.1));
        }
        if x1 < area.x0 || x0 > area.x1 || y1 < area.y0 || y0 > area.y1 {
            continue;
        }
        let bounds = Rect::new(x0 - width, y0 - width, x1 + width, y1 + width);
        if names.iter().any(|n| n.x0 < bounds.x1 && bounds.x0 < n.x1 && n.y0 < bounds.y1 && bounds.y0 < n.y1) {
            continue;
        }
        let alpha = mark.country.ink() * smoothstep(MARK_FACING, 0.35, facing);
        let colour = [ink[0], ink[1], ink[2], alpha];
        for &[a, b] in &glass {
            draw::segment(p, a, b, width, colour, area);
        }
    }
}
