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
pub(super) fn paint(p: &mut Painter, orbit: &Orbit, view: View, area: Rect, disc: Disc) {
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
            line(p, point(column), point(column + 1), 0.0026 * r, if near { 0.55 } else { 0.32 });
        }
    }

    // The coasts, in ink.
    for &[a, b] in &orbit.coast {
        line(p, a, b, 0.0050 * r, 0.92);
    }

    // The mountains: a little peak on every other cell of them, staggered
    // so they read as a range and not a grid.
    let cell = disc.r * std::f32::consts::PI / ROWS as f32;
    for row in (0..ROWS).step_by(2) {
        for column in ((row / 2) % 2..COLUMNS).step_by(2) {
            let Some(c) = orbit.drawn_cell(row * COLUMNS + column) else { continue };
            if !matches!(c.biome, Biome::Mountains | Biome::SnowyPeaks) {
                continue;
            }
            let latitude = 90.0 - (row as f32 + 0.5) * 180.0 / ROWS as f32;
            let longitude = -180.0 + (column as f32 + 0.5) * 360.0 / COLUMNS as f32;
            let e = to_eye(view, super::on_sphere(latitude, longitude));
            if e[2] < 0.25 {
                continue;
            }
            let (x, y) = draw::on_glass(disc, e);
            let s = cell * 0.9;
            let alpha = 0.8 * smoothstep(0.25, 0.5, e[2]);
            let width = 0.0032 * r;
            draw::segment(p, (x - s, y - s * 0.45), (x, y + s * 0.55), width, pen(alpha), area);
            draw::segment(p, (x, y + s * 0.55), (x + s, y - s * 0.45), width, pen(alpha), area);
        }
    }

    // The rim: a strong line and a fine one outside it, as a globe's
    // meridian ring is drawn.
    let k = ink;
    draw::ring(p, disc, (0.996, 1.010), 160, area, |_| ([k[0], k[1], k[2], 0.95], [k[0], k[1], k[2], 0.95]));
    draw::ring(p, disc, (1.028, 1.034), 160, area, |_| ([k[0], k[1], k[2], 0.7], [k[0], k[1], k[2], 0.7]));
}
