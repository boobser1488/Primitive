//! Crack-free triangulation of merged cube faces. The merge key is opaque here.
use crate::faces::Face;
use bad_engine_core::{CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};

/// A unit face in a plane, keyed by the caller's complete material and light
/// signature. Equal keys promise that the shared edge may disappear.
#[derive(Clone, Copy)]
pub struct Mergeable {
    pub face: u8,
    // Any of these can be the vertical axis. A byte moved merged faces
    // above 255 down into the mountain while unmerged faces stayed put.
    pub plane: u16,
    pub u: u16,
    pub v: u16,
    pub key: u64,
}

/// Append maximal rectangles in scan order. Cells must be sorted by
/// `(face, plane, key, v, u)`; `max_run` is the caller's largest encodable UV.
pub fn scan_sorted(
    faces_left: &[Mergeable],
    covered: &mut Vec<u64>,
    max_run: usize,
    rects: &mut Vec<PlaneRect>,
) {
    let mut plane_start = 0usize;
    while plane_start < faces_left.len() {
        let plane_head = faces_left[plane_start];
        let mut plane_end = plane_start + 1;
        while plane_end < faces_left.len()
            && faces_left[plane_end].face == plane_head.face
            && faces_left[plane_end].plane == plane_head.plane
        {
            plane_end += 1;
        }
        let plane = &faces_left[plane_start..plane_end];
        plane_start = plane_end;

        let face_index = plane_head.face as usize;
        let (u_count, v_count) = plane_extent(face_index);

        let mut start = 0usize;
        while start < plane.len() {
            let head = plane[start];
            let mut end = start + 1;
            while end < plane.len() && plane[end].key == head.key {
                end += 1;
            }
            let group = &plane[start..end];
            start = end;

            let words = (u_count * v_count).div_ceil(64);
            covered.clear();
            covered.resize(words, 0);
            for cell in group {
                let bit = cell.v as usize * u_count + cell.u as usize;
                covered[bit / 64] |= 1 << (bit % 64);
            }
            let occupied = |covered: &[u64], u: usize, v: usize| {
                let bit = v * u_count + u;
                covered[bit / 64] & (1 << (bit % 64)) != 0
            };

            for cell in group {
                let (u0, v0) = (cell.u as usize, cell.v as usize);
                if !occupied(covered, u0, v0) {
                    continue; // already inside a rectangle emitted earlier
                }
                // Both runs stop at `max_run` as well as at the plane's
                // edge, because a rectangle longer than that cannot say how
                // long it is. Splitting it in two costs one extra quad and
                // keeps the texture in step with the blocks; see `max_run`.
                let mut width = 1;
                while u0 + width < u_count && width < max_run && occupied(covered, u0 + width, v0) {
                    width += 1;
                }
                let mut height = 1;
                while v0 + height < v_count
                    && height < max_run
                    && (0..width).all(|step| occupied(covered, u0 + step, v0 + height))
                {
                    height += 1;
                }
                for row in 0..height {
                    for step in 0..width {
                        let bit = (v0 + row) * u_count + u0 + step;
                        covered[bit / 64] &= !(1 << (bit % 64));
                    }
                }

                rects.push(PlaneRect {
                    u0: u0 as u32,
                    v0: v0 as u32,
                    w: width as u32,
                    h: height as u32,
                    key: head.key,
                    face: plane_head.face,
                    plane: u32::from(plane_head.plane),
                });
            }
        }
    }
}

/// One merged rectangle, before it is turned into four vertices.
///
/// Held rather than emitted straight away because a rectangle cannot be
/// judged alone: which vertices its edges need depends on the
/// rectangles beside it, and those may belong to another material. See
/// `t_points`.
#[derive(Clone, Copy)]
pub struct PlaneRect {
    pub u0: u32,
    pub v0: u32,
    pub w: u32,
    pub h: u32,
    pub key: u64,
    /// Which of the six directions, and which slice along its normal.
    /// Carried so that rectangles from every plane of the chunk can sit
    /// in one list and be checked against each other -- see
    /// `mark_corners` and `t_points`.
    pub face: u8,
    pub plane: u32,
}

/// The lattice points strictly inside a rectangle's four edges: where
/// some other quad's corner lands on it. `u` values along the bottom
/// and top edges, `v` values up the left and right, each ascending.
#[derive(Default, Debug)]
pub struct EdgePoints {
    pub bottom: Vec<u32>,
    pub top: Vec<u32>,
    pub left: Vec<u32>,
    pub right: Vec<u32>,
}

impl EdgePoints {
    fn clear(&mut self) {
        self.bottom.clear();
        self.top.clear();
        self.left.clear();
        self.right.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn len(&self) -> usize {
        self.bottom.len() + self.top.len() + self.left.len() + self.right.len()
    }
}

/// One bit per cell corner, including both ends of the chunk.
pub const LATTICE_X: usize = CHUNK_SIZE_X + 1;
pub const LATTICE_Y: usize = CHUNK_SIZE_Y + 1;
pub const LATTICE_Z: usize = CHUNK_SIZE_Z + 1;

pub fn lattice_index(x: usize, y: usize, z: usize) -> usize {
    (x * LATTICE_Y + y) * LATTICE_Z + z
}

/// Where a rectangle's (u, v) sits in the chunk, given its face.
fn rect_corner_cell(
    r: &PlaneRect,
    face_defs: &[Face; 6],
    u: usize,
    v: usize,
) -> (usize, usize, usize) {
    let face = &face_defs[r.face as usize];
    let n = face.normal_axis;
    let (a, b) = other_axes(n);
    let mut p = [0usize; 3];
    p[n] = r.plane as usize + face.corners[0][n] as usize;
    p[a] = u;
    p[b] = v;
    (p[0], p[1], p[2])
}

/// Every corner of every quad in the chunk, as one bitset.
///
/// **Found by lookup, not by comparison.** Setting every rectangle's
/// four corners and then walking each rectangle's perimeter is a few
/// thousand bit tests per chunk and no pairwise anything.
///
/// The `extra_corners` are **the corners the rectangle list does not
/// contain.** A face lit unevenly at its corners -- every crease, every
/// step, the foot of every wall -- never enters the list: it is drawn
/// as itself. Its corners are corners all the same, and they are
/// exactly the ones that land on the edges of the long rectangles
/// beside them, because that is where creases are. Built by
/// `build_mesh` as it emits those faces, and folded in here.
///
/// **Three wrong answers came before that one, and the numbers are
/// kept.** The near-field count -- holes in a flat face, thirty frames,
/// one seat -- was 52 with no cutting, 44 cutting within a plane, 45
/// cutting across the whole chunk, and 4 with the merge switched off
/// entirely. So forty holes were the merge's and none of the cutting
/// reached them. The chunk seam was the obvious suspect: marking every
/// boundary cell corner cured it and cost a flat roof forty-six quads;
/// a grid of every fourth cell along the seam changed nothing (45);
/// marking the seam wherever the neighbouring chunk's block or light
/// changed -- read out of the cache -- changed nothing either (45), at
/// the price of the every-cell version. None of them could have worked,
/// because the corners were never on the seam: they were on the faces
/// the list had skipped. With those in, the count fell to eighteen --
/// and eighteen is what the terrain shows *with the merge switched off
/// entirely*, at the same render distance, at the same pixels: ledges
/// and trenches a pixel wide, seen edge-on, which no mesher can close.
/// Against that control the cracks the merge itself makes are 34 with
/// no cutting, 26 to 27 with any cutting that stops at the rectangle
/// list, and 0 with these corners in.
pub fn mark_corners(
    rects: &[PlaneRect],
    lattice: &mut Vec<u64>,
    face_defs: &[Face; 6],
    extra_corners: &[u64],
) {
    lattice.clear();
    lattice.resize((LATTICE_X * LATTICE_Y * LATTICE_Z).div_ceil(64), 0);
    for r in rects {
        let (u0, v0, u1, v1) = (
            r.u0 as usize,
            r.v0 as usize,
            (r.u0 + r.w) as usize,
            (r.v0 + r.h) as usize,
        );
        for (u, v) in [(u0, v0), (u1, v0), (u0, v1), (u1, v1)] {
            let (x, y, z) = rect_corner_cell(r, face_defs, u, v);
            let i = lattice_index(x, y, z);
            lattice[i / 64] |= 1 << (i % 64);
        }
    }
    for (word, marks) in lattice.iter_mut().zip(extra_corners) {
        *word |= *marks;
    }
}

/// The corners of other quads that lie strictly inside this rectangle's
/// edges -- its T-junctions -- whichever plane they came from.
///
/// **This is the whole of the white-speck fix**, and the fault it
/// removes is worth stating exactly. A greedy merge makes rectangles of
/// different lengths meet edge to edge: a long one may run from u=0 to
/// u=8 while the two beside it stop and start at u=4. The long
/// rectangle's edge and the short ones' edges lie on the same line, but
/// the point u=4 is a *vertex of one and the interior of an edge of the
/// other* -- a T-junction. The two triangles either side of it are then
/// rasterised from different equations, floating point does not promise
/// they agree to the last bit, and where they disagree a pixel belongs
/// to neither. Behind it is whatever is behind it: the sky, or the
/// block one cell back.
///
/// **Across planes, not within one -- and that was the second lesson.**
/// The first version looked only at the rectangles in the same plane,
/// and photographed looking *down* it was clean. Photographed looking
/// *along* the ground it was not: a long side face of a bank meets the
/// top faces of the blocks in front of it at a right angle, and every
/// one of those top faces puts a corner on the side face's edge. The
/// instrument that found it paints each face direction a flat colour,
/// and the picture was a red pixel -- a top face -- in the middle of a
/// blue wall. So the lattice holds the corners of every quad in the
/// chunk, in world cells, and a rectangle collects every set bit
/// strictly inside any of its edges.
///
/// A rectangle one cell wide has no interior on its short edges and
/// the range is empty, which is why an unmerged face never collects
/// anything.
pub fn t_points(
    rect: &PlaneRect,
    lattice: &[u64],
    face_defs: &[Face; 6],
    out: &mut EdgePoints,
    close: bool,
) {
    out.clear();
    if !close {
        return;
    }
    let at = |u: usize, v: usize| {
        let (x, y, z) = rect_corner_cell(rect, face_defs, u, v);
        let i = lattice_index(x, y, z);
        lattice[i / 64] & (1 << (i % 64)) != 0
    };
    let (u0, v0) = (rect.u0 as usize, rect.v0 as usize);
    let (u1, v1) = (u0 + rect.w as usize, v0 + rect.h as usize);
    for u in u0 + 1..u1 {
        if at(u, v0) {
            out.bottom.push(u as u32);
        }
        if at(u, v1) {
            out.top.push(u as u32);
        }
    }
    for v in v0 + 1..v1 {
        if at(u0, v) {
            out.left.push(v as u32);
        }
        if at(u1, v) {
            out.right.push(v as u32);
        }
    }
}

/// Triangulates a rectangle whose edges carry extra vertices, into
/// exactly `points + 2` triangles, none of them degenerate.
///
/// **Why not cut the rectangle into smaller rectangles, which is what
/// this used to do.** A cut through a rectangle costs two triangles per
/// piece, and it puts a *new* corner on the far edge -- which is a new
/// T-junction for whatever lies beyond that edge, so the cutting had to
/// be repeated until nothing moved: sixty-four passes, because eight
/// left thirty-six holes where sixty-four left eighteen. Measured on
/// the benchmark seat at a render distance of twenty-four, the cutting
/// added 212 000 triangles to a 538 000-triangle frame and 0.22 ms to a
/// 0.76 ms solid pass -- and a flat-colour run showed the whole
/// fragment shader costs 0.08 ms, so the pass is paying for triangles,
/// not pixels. Inserting the vertex into the edge instead creates no
/// corner anywhere, needs one pass, and a rectangle with `k` points on
/// its boundary is `k + 2` triangles, which is the least any
/// triangulation of `k + 4` vertices can be.
///
/// **The construction, because a fan from a corner does not work.**
/// A fan from corner A puts A, a point on edge AB and B in one
/// triangle, which has no area: the point is still not a vertex of
/// anything drawn and the T-junction is still there. So: the left
/// column (A, its points, D) is fanned from the first point on the
/// bottom edge -- or B when there is none -- which lies off the column's
/// line; the right column (B, its points, C) from the last point on the
/// top edge, or D; and what is left is a strip between the bottom chain
/// and the top chain, two rows on two different lines, zipped together
/// in order of `u`. Every triangle has two vertices on one line and its
/// third on another, so none is flat.
///
/// `corners` are the vertex indices of A, B, C, D -- the (0,0), (w,0),
/// (w,h), (0,h) corners in (u, v) -- and the points follow from
/// `first_point` in the order `t_points` filled them; `ccw` says whether
/// the face's own winding runs counter-clockwise in (u, v), and the
/// output is flipped to match when it does not. Indices come out in
/// (u, v) counter-clockwise order otherwise.
///
/// The first triangle written always names the polygon's lowest vertex
/// index, like every other quad in the mesh: that is how the tests find
/// where one polygon ends and the next begins. See `polygon_runs`.
pub fn triangulate_edged_rect(
    points: &EdgePoints,
    corners: [u32; 4],
    first_point: u32,
    ccw: bool,
    out: &mut Vec<u32>,
) {
    let start = out.len();
    // Local numbering of the points: bottom, top, left, right, in the
    // order `t_points` filled them.
    let (a, b, c, d) = (corners[0], corners[1], corners[2], corners[3]);
    let bottom = |i: usize| first_point + i as u32;
    let top = |i: usize| first_point + (points.bottom.len() + i) as u32;
    let left = |i: usize| first_point + (points.bottom.len() + points.top.len() + i) as u32;
    let right = |i: usize| {
        first_point + (points.bottom.len() + points.top.len() + points.left.len() + i) as u32
    };

    let mut emit = |p: u32, q: u32, r: u32| {
        if ccw {
            out.extend_from_slice(&[p, q, r]);
        } else {
            out.extend_from_slice(&[p, r, q]);
        }
    };

    // The apex for the left column: off the line u = u0.
    let p_apex = if points.bottom.is_empty() {
        b
    } else {
        bottom(0)
    };
    // ...and for the right column: off the line u = u1.
    let q_apex = if points.top.is_empty() {
        d
    } else {
        top(points.top.len() - 1)
    };

    // Left column, bottom to top: A, its points, D.
    let mut prev = a;
    for i in 0..points.left.len() {
        emit(prev, p_apex, left(i));
        prev = left(i);
    }
    emit(prev, p_apex, d);

    // Right column, bottom to top: B, its points, C.
    let mut prev = b;
    for i in 0..points.right.len() {
        emit(prev, right(i), q_apex);
        prev = right(i);
    }
    emit(prev, c, q_apex);

    // The strip between: the bottom chain from the left apex to B and
    // the top chain from D to the right apex, zipped by u.
    let lower_u = |i: usize| -> u32 {
        if i < points.bottom.len() {
            points.bottom[i]
        } else {
            u32::MAX
        }
    };
    let lower_id = |i: usize| -> u32 {
        if i < points.bottom.len() {
            bottom(i)
        } else {
            b
        }
    };
    let lower_len = points.bottom.len() + 1;
    let upper_u = |j: usize| -> u32 {
        if j == 0 {
            0
        } else {
            points.top[j - 1]
        }
    };
    let upper_id = |j: usize| -> u32 {
        if j == 0 {
            d
        } else {
            top(j - 1)
        }
    };
    let upper_len = points.top.len() + 1;
    let (mut i, mut j) = (0usize, 0usize);
    while i + 1 < lower_len || j + 1 < upper_len {
        let take_lower =
            j + 1 >= upper_len || (i + 1 < lower_len && lower_u(i + 1) <= upper_u(j + 1));
        if take_lower {
            emit(lower_id(i), lower_id(i + 1), upper_id(j));
            i += 1;
        } else {
            emit(lower_id(i), upper_id(j + 1), upper_id(j));
            j += 1;
        }
    }

    // The triangle that names the lowest index goes first. Triangle
    // order is nothing to the rasteriser; see the note above.
    let base = *corners.iter().min().expect("four corners");
    let found = out[start..]
        .chunks_exact(3)
        .position(|tri| tri.contains(&base))
        .expect("a corner is a vertex of some triangle");
    if found != 0 {
        let (head, rest) = out[start..].split_at_mut(3);
        head.swap_with_slice(&mut rest[(found - 1) * 3..found * 3]);
    }
}

/// How many cells a face direction's plane is, along the two axes a
/// rectangle grows in.
///
/// A chunk is taller than it is wide, so the plane a face
/// tiles is square for the two vertical directions and a tall strip for
/// the four sideways ones.
#[inline]
pub fn plane_extent(face_index: usize) -> (usize, usize) {
    let axis_size = |axis: usize| match axis {
        0 => CHUNK_SIZE_X,
        1 => CHUNK_SIZE_Y,
        _ => CHUNK_SIZE_Z,
    };
    let normal_axis = match face_index {
        0 | 1 => 1,
        2 | 3 => 0,
        _ => 2,
    };
    let (axis_a, axis_b) = other_axes(normal_axis);
    (axis_size(axis_a), axis_size(axis_b))
}

#[inline]
pub fn other_axes(normal_axis: usize) -> (usize, usize) {
    match normal_axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

#[cfg(test)]
#[path = "rectangles_tests.rs"]
mod tests;
