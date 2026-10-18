//! What the smooth, hexagonal and chart globes are drawn out of: polygons
//! with a colour at every corner, clipped to the globe's area, through the
//! interface's own pass.
//!
//! **Clipped here, on the processor, because nothing else will.** The pixel
//! globe walks the area cell by cell and so never draws outside it; a mesh
//! of a globe four times too big for its rectangle -- the panel's close
//! look is exactly that, `MOST_ZOOM` in a square a third of the screen wide
//! -- would paint the whole panel and half the screen. The interface pass
//! has no scissor per quad, and asking for one would be a draw call per
//! clipped piece.
//!
//! **Always whole pairs of triangles.** The card does not care, but the
//! snapshot harness (`ui::preview`) reads the vertex stream six at a time
//! as the quads every other screen is made of, and a lone triangle would
//! shear every quad after it into the next. A fan with an odd count is
//! finished with a triangle of no area, which the card and the harness
//! both draw as nothing.

use super::{Disc, Painter, Rect};
use crate::ui::hotbar::{HotbarVertex, UNTEXTURED};

/// A corner of a polygon on the glass, and its colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Corner {
    pub x: f32,
    pub y: f32,
    pub c: [f32; 4],
}

impl Corner {
    pub fn new((x, y): (f32, f32), c: [f32; 4]) -> Self {
        Self { x, y, c }
    }

    fn towards(self, other: Corner, t: f32) -> Corner {
        let mut c = [0.0; 4];
        for (k, out) in c.iter_mut().enumerate() {
            *out = self.c[k] + (other.c[k] - self.c[k]) * t;
        }
        Corner { x: self.x + (other.x - self.x) * t, y: self.y + (other.y - self.y) * t, c }
    }
}

fn push(p: &mut Painter, v: Corner) {
    p.vertices.push(HotbarVertex { position: [v.x, v.y], uv: [0.0, 0.0], tex_layer: UNTEXTURED, tint: v.c });
}

/// One edge of the clip rectangle: how far inside it a point is.
fn inside(edge: usize, clip: Rect, v: Corner) -> f32 {
    match edge {
        0 => v.x - clip.x0,
        1 => clip.x1 - v.x,
        2 => v.y - clip.y0,
        _ => clip.y1 - v.y,
    }
}

/// The most corners a polygon is handed with: a mesh quad's four, a
/// hexagon's fan quad's four, the disc's hundred and twenty.
const MOST: usize = 128;

/// A convex polygon, clipped to `clip` (Sutherland-Hodgman, the colour
/// carried along each cut edge) and fanned into triangles.
///
/// **Nothing allocated.** It is called tens of thousands of times a frame
/// while the globe turns, and a `Vec` a call -- two, with the clipping --
/// was a measurable share of the frame. A polygon wholly inside, which is
/// nearly all of them, goes straight to the vertex list.
pub(super) fn polygon(p: &mut Painter, points: &[Corner], clip: Rect) {
    if points.len() < 3 {
        return;
    }
    if points.iter().all(|&v| (0..4).all(|edge| inside(edge, clip, v) >= 0.0)) {
        fan(p, points);
        return;
    }
    let mut a = [points[0]; MOST + 4];
    let mut b = [points[0]; MOST + 4];
    let mut count = points.len().min(MOST);
    a[..count].copy_from_slice(&points[..count]);
    for edge in 0..4 {
        if count < 3 {
            return;
        }
        let mut out = 0;
        for i in 0..count {
            let (from, to) = (a[i], a[(i + 1) % count]);
            let (df, dt) = (inside(edge, clip, from), inside(edge, clip, to));
            if df >= 0.0 && out < b.len() {
                b[out] = from;
                out += 1;
            }
            if (df >= 0.0) != (dt >= 0.0) && out < b.len() {
                b[out] = from.towards(to, df / (df - dt));
                out += 1;
            }
        }
        std::mem::swap(&mut a, &mut b);
        count = out;
    }
    if count >= 3 {
        fan(p, &a[..count]);
    }
}

/// A polygon already inside, fanned from its first corner, finished with
/// a triangle of no area if the count is odd.
fn fan(p: &mut Painter, poly: &[Corner]) {
    for i in 1..poly.len() - 1 {
        push(p, poly[0]);
        push(p, poly[i]);
        push(p, poly[i + 1]);
    }
    if (poly.len() - 2) % 2 == 1 {
        for _ in 0..3 {
            push(p, poly[0]);
        }
    }
}

/// A straight line `width` thick, clipped to `clip` (Liang-Barsky).
pub(super) fn segment(p: &mut Painter, a: (f32, f32), b: (f32, f32), width: f32, colour: [f32; 4], clip: Rect) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (q, r) in [(-dx, a.0 - clip.x0), (dx, clip.x1 - a.0), (-dy, a.1 - clip.y0), (dy, clip.y1 - a.1)] {
        if q == 0.0 {
            if r < 0.0 {
                return;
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
            return;
        }
    }
    let from = (a.0 + dx * t0, a.1 + dy * t0);
    let to = (a.0 + dx * t1, a.1 + dy * t1);
    super::bar(p, from, to, width, colour);
}

/// A band round the disc from `inner` to `outer` radii (in discs), its
/// colour at each angle given inside and outside: the air round a planet.
pub(super) fn ring(
    p: &mut Painter,
    disc: Disc,
    (inner, outer): (f32, f32),
    segments: usize,
    clip: Rect,
    colour: impl Fn(f32) -> ([f32; 4], [f32; 4]),
) {
    let at = |angle: f32, r: f32| (disc.cx + angle.cos() * r * disc.r, disc.cy + angle.sin() * r * disc.r);
    let step = std::f32::consts::TAU / segments as f32;
    for k in 0..segments {
        let (a0, a1) = (k as f32 * step, (k + 1) as f32 * step);
        let ((i0, o0), (i1, o1)) = (colour(a0), colour(a1));
        polygon(
            p,
            &[
                Corner::new(at(a0, inner), i0),
                Corner::new(at(a1, inner), i1),
                Corner::new(at(a1, outer), o1),
                Corner::new(at(a0, outer), o0),
            ],
            clip,
        );
    }
}

/// The whole disc in one colour, `scale` of its radius.
pub(super) fn fill_disc(p: &mut Painter, disc: Disc, scale: f32, colour: [f32; 4], clip: Rect) {
    const SEGMENTS: usize = 120;
    let points: Vec<Corner> = (0..SEGMENTS)
        .map(|k| {
            let a = k as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            Corner::new((disc.cx + a.cos() * disc.r * scale, disc.cy + a.sin() * disc.r * scale), colour)
        })
        .collect();
    polygon(p, &points, clip);
}

/// **The globe as a mesh with a colour at every corner**, laid over the
/// part of the area the disc covers: a grid `down` cells down the screen
/// whatever the zoom (so the cost is the screen's), every corner outside
/// the disc pulled in to its rim. `sample` is asked once a corner, with the
/// point of the sphere under it in the eye's frame (`z` toward the eye), and
/// answers its colour and an *edge key* -- the quantity whose sharp edges
/// the mesh should follow (the share of sea, for a coast).
///
/// A grid on the glass and not rings round the disc, because the disc is
/// most often bigger than its area once the player comes closer: rings
/// would spend their corners off the screen and draw what is on it from a
/// handful. A quad wholly outside the disc is left out; one the rim crosses
/// has its outside corners on the rim, which is a polygon of the circle as
/// fine as the grid.
///
/// **A coast is drawn finer than the grid.** The card blends a colour
/// straight across a triangle, so an edge sharper than a quad comes out as
/// the quad's own staircase: at a corner every five pixels, every coast was
/// a saw. A quad whose corners disagree about the key by more than a third
/// is cut again three by three (`SPLIT`), which is a tenth of the quads and
/// half again the samples -- against four times them all for a grid twice
/// as fine. And every quad, cut or not, is split along the diagonal the key
/// changes least on, so the triangles lie along a coast and not across it.
pub(super) fn mesh(p: &mut Painter, area: Rect, disc: Disc, down: usize, mut sample: impl FnMut([f32; 3]) -> ([f32; 4], f32)) {
    const SPLIT: usize = 3;
    let (x0, x1) = (area.x0.max(disc.cx - disc.r), area.x1.min(disc.cx + disc.r));
    let (y0, y1) = (area.y0.max(disc.cy - disc.r), area.y1.min(disc.cy + disc.r));
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    // The interface is two units tall whatever the window: a cell is a
    // fixed share of the screen, so the panel's small close look costs a
    // small mesh.
    let cell = 2.0 / down.max(1) as f32;
    let columns = ((x1 - x0) / cell).ceil().max(1.0) as usize;
    let rows = ((y1 - y0) / cell).ceil().max(1.0) as usize;
    let (dx, dy) = ((x1 - x0) / columns as f32, (y1 - y0) / rows as f32);
    let mut corner = |x: f32, y: f32| {
        let (mut u, mut v) = ((x - disc.cx) / disc.r, (y - disc.cy) / disc.r);
        let d = u * u + v * v;
        if d > 1.0 {
            let l = d.sqrt();
            u /= l;
            v /= l;
        }
        let z = (1.0 - u * u - v * v).max(0.0).sqrt();
        let (c, key) = sample([u, v, z]);
        (Corner::new((disc.cx + u * disc.r, disc.cy + v * disc.r), c), key)
    };
    let mut grid = Vec::with_capacity((columns + 1) * (rows + 1));
    for j in 0..=rows {
        for i in 0..=columns {
            grid.push(corner(x0 + i as f32 * dx, y0 + j as f32 * dy));
        }
    }
    let quad = |p: &mut Painter, [a, b, c, d]: [(Corner, f32); 4]| {
        if (a.1 - c.1).abs() <= (b.1 - d.1).abs() {
            polygon(p, &[a.0, b.0, c.0, d.0], area);
        } else {
            polygon(p, &[b.0, c.0, d.0, a.0], area);
        }
    };
    let mut fine = Vec::with_capacity((SPLIT + 1) * (SPLIT + 1));
    for j in 0..rows {
        for i in 0..columns {
            let (qx0, qy0) = (x0 + i as f32 * dx, y0 + j as f32 * dy);
            let near = (disc.cx.clamp(qx0, qx0 + dx), disc.cy.clamp(qy0, qy0 + dy));
            if (near.0 - disc.cx).hypot(near.1 - disc.cy) > disc.r {
                continue;
            }
            let at = |i: usize, j: usize| grid[j * (columns + 1) + i];
            let corners = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            let keys = corners.map(|c| c.1);
            let spread = keys.iter().fold(f32::MIN, |m, &k| m.max(k)) - keys.iter().fold(f32::MAX, |m, &k| m.min(k));
            if spread <= 1.0 / 3.0 {
                quad(p, corners);
                continue;
            }
            fine.clear();
            for b in 0..=SPLIT {
                for a in 0..=SPLIT {
                    fine.push(match (a, b) {
                        (0, 0) => corners[0],
                        (SPLIT, 0) => corners[1],
                        (SPLIT, SPLIT) => corners[2],
                        (0, SPLIT) => corners[3],
                        _ => corner(qx0 + a as f32 * dx / SPLIT as f32, qy0 + b as f32 * dy / SPLIT as f32),
                    });
                }
            }
            let f = |a: usize, b: usize| fine[b * (SPLIT + 1) + a];
            for b in 0..SPLIT {
                for a in 0..SPLIT {
                    quad(p, [f(a, b), f(a + 1, b), f(a + 1, b + 1), f(a, b + 1)]);
                }
            }
        }
    }
}

/// Where a point of the sphere (eye's frame) is drawn: on the disc, or --
/// behind the rim -- pulled out to it, which is where a hexagon or a line
/// that goes round the edge is seen to go.
pub(super) fn on_glass(disc: Disc, e: [f32; 3]) -> (f32, f32) {
    let (mut u, mut v) = (e[0], e[1]);
    if e[2] < 0.0 {
        let l = u.hypot(v).max(1e-6);
        u /= l;
        v /= l;
    }
    (disc.cx + u * disc.r, disc.cy + v * disc.r)
}

pub(super) fn normalise(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / l, v[1] / l, v[2] / l]
}

pub(super) fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub(super) fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A colour written as the bytes a paint program shows, as the linear
/// light the interface pass is handed (`hotbar.wgsl` writes to an sRGB
/// target, so a tint of 0.5 is drawn as 188 and not 128). The overview's
/// palette is passed raw, as the pixel globe has always passed it; this is
/// for the new styles' own colours, which were chosen by eye in bytes.
pub(super) fn srgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    let decode = |byte: u8| (f32::from(byte) / 255.0).powf(2.2);
    [decode(r), decode(g), decode(b)]
}
