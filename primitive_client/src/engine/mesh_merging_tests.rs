use super::*;
use crate::logic::chunk_manager::ChunkManager;
use primitive_shared::types::{ChunkPos, BLOCK_STONE, CHUNK_VOLUME};
use primitive_shared::worldgen::WorldGen;

/// Which world axis each half of a face's texture coordinate runs
/// along, read straight off `face_uv`'s six expressions by hand.
///
/// Written out again rather than derived from `UV_SOURCE`, which is
/// the point: a test that asked the table what the table says would
/// pass however the table was wrong. Getting this mapping backwards
/// is the mistake a merged mesh actually makes, and what it looks
/// like is a texture stretched across a wall one way and squeezed
/// the other -- which no single-cell face can ever show, so nothing
/// else in the suite would catch it.
fn uv_axes(face: usize) -> (usize, usize) {
    match face {
        0 | 1 => (0, 2), // +Y, -Y: u runs along x, v along z
        2 | 3 => (2, 1), // +X, -X: u runs along z, v along y
        _ => (0, 1),     // +Z, -Z: u runs along x, v along y
    }
}

fn normal_axis_of(face: usize) -> usize {
    match face {
        0 | 1 => 1,
        2 | 3 => 0,
        _ => 2,
    }
}

#[test]
fn the_axis_table_agrees_with_the_face_uv_it_stands_in_for() {
    for face in 0..6 {
        for x in [0.0f32, 1.0] {
            for y in [0.0f32, 1.0] {
                for z in [0.0f32, 1.0] {
                    let corner = [x, y, z];
                    assert_eq!(
                        spanning_uv(face, corner, [1.0; 3]),
                        face_uv(face, corner),
                        "face {face}, corner {corner:?}"
                    );
                }
            }
        }
    }
}

/// One quad as these tests want to read it: which of the six
/// directions it faces, where its four corners are, and what
/// texture coordinate each of them asks for.
type Quad = (usize, [[f32; 3]; 4], [[f32; 2]; 4]);

/// The polygons in a run of indices, as `(base vertex, triangles)`.
///
/// One quad is six indices; a rectangle with a T-junction closed on
/// its edge is more. Either way a polygon's vertices are one run,
/// its triangles are consecutive, its *first* triangle names its
/// lowest vertex (every emitter in `build_mesh` promises that -- see
/// the rotated diagonal there and `triangulate_edged_rect`), and
/// every later triangle of it names some index at or above that
/// base and at or below the highest index seen so far. A triangle
/// that names something below the base, or something past the top,
/// starts the next polygon -- whichever order the polygons' vertex
/// runs come in, which after filing by direction is not the order
/// of the indices.
fn polygons_in(indices: &[u32]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut triangles = indices.chunks_exact(3).peekable();
    while let Some(first) = triangles.next() {
        let base = *first.iter().min().expect("three indices") as usize;
        let mut top = *first.iter().max().expect("three indices") as usize;
        let mut count = 1usize;
        while let Some(next) = triangles.peek() {
            let low = *next.iter().min().expect("three indices") as usize;
            if low < base || low > top {
                break;
            }
            top = top.max(*next.iter().max().expect("three indices") as usize);
            triangles.next();
            count += 1;
        }
        out.push((base, count));
    }
    out
}

/// The index groups of the two passes a merge can touch: the seven
/// solid groups, then the leaves.
fn index_groups(mesh: &MeshBuffers) -> Vec<&[u32]> {
    let mut groups = Vec::new();
    let mut from = 0usize;
    for end in mesh.solid_groups {
        groups.push(&mesh.indices[from..end as usize]);
        from = end as usize;
    }
    groups.push(&mesh.indices[mesh.solid_index_count as usize..mesh.leaf_end as usize]);
    groups
}

/// Every quad in the two passes a merge can touch. A polygon with
/// T-junction vertices on its edges is read as the rectangle its
/// first four vertices span: see `emit_merged`.
fn quads(mesh: &MeshBuffers) -> Vec<Quad> {
    let mut out = Vec::new();
    for group in index_groups(mesh) {
        for (base, _) in polygons_in(group) {
            let face = ((mesh.vertices[base].light() >> 10) & 7) as usize;
            let mut positions = [[0.0f32; 3]; 4];
            let mut uvs = [[0.0f32; 2]; 4];
            for step in 0..4 {
                positions[step] = mesh.vertices[base + step].position;
                uvs[step] = mesh.vertices[base + step].uv();
            }
            out.push((face, positions, uvs));
        }
    }
    out
}

/// The quads of [`quads`] with every corner on a whole block -- which is
/// every quad the merge can have made, a rectangle being whole cells by
/// construction.
///
/// **Not every quad of a terrain chunk is a cell face any more.** The
/// ordinary world grows its trees out of pieces (`types::is_branch`), and
/// a piece is a box a few sixteenths across in the solid pass, its
/// picture quantised to fine texels. Asked whether bark six sixteenths
/// wide "covers exactly its cells", the merge tests went red on geometry
/// the merge never touches (0.3775 against 0.375, and two pieces of one
/// bough rounding to the same cell). Filtering by the grid rather than by
/// block keeps them blind to the next model too, without hiding a single
/// rectangle.
fn grid_quads(mesh: &MeshBuffers) -> Vec<Quad> {
    quads(mesh)
        .into_iter()
        .filter(|(_, positions, _)| positions.iter().flatten().all(|c| c.fract() == 0.0))
        .collect()
}

fn span(values: impl Iterator<Item = f32>) -> f32 {
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for value in values {
        lo = lo.min(value);
        hi = hi.max(value);
    }
    hi - lo
}

/// A merged rectangle covers exactly the cells it says it does.
///
/// **Exactly**, and that word is load-bearing now. The mesh grew a
/// hair past its own edge for one revision, to plug the seam the
/// merge opens; that turned out to be the wrong place to do it (see
/// the note above `MERGE_COPLANAR_FACES`), and it has been backed
/// out. If this ever has to be loosened again, something has put
/// geometry back off the grid.
#[track_caller]
fn covers(actual: f32, cells: f32) {
    assert_eq!(actual, cells, "a rectangle of {cells} cells spans {actual}");
}

/// Every face the world plainly shows is drawn exactly once.
///
/// **The instrument that found the last fourteen specks.** With the
/// merge on, a horizontal sweep painted by face direction kept
/// showing single pixels of a *side* face inside a *top* face at the
/// foot of walls; with the merge off it did not. Cutting more found
/// nothing, drawing merged quads first found nothing, and shattering
/// every rectangle back to single cells -- the same geometry as no
/// merge at all, through the merge's own emitter -- found nothing
/// either: still fourteen. Identical positions, identical
/// attributes, identical winding, a different count. The one thing
/// left that could differ was the *set* of cells drawn: a face the
/// direct path emits and the merge path loses. A lost top face at
/// middle distance is a few pixels wide and one or two tall, seen
/// edge-on, and what shows through it is the wall behind -- which is
/// the speck exactly.
///
/// So this asks the question the pictures could not: for every cell
/// that certainly has a face -- an opaque cube with air on that side,
/// inside the chunk so no neighbour is needed -- how many quads of
/// that direction cover it? The answer has to be one. Zero is a hole
/// and two is a fight, and the test names the cell either way.
#[test]
fn every_face_the_world_shows_is_drawn_exactly_once() {
    use primitive_shared::blocks::{definition, Shape};
    use primitive_shared::types::{is_opaque, BLOCK_AIR};
    let face_defs = faces();
    for seed in [1337u32, 7, 2024] {
        // **Not always chunk zero.** The walk needs an opaque cell
        // with air beside it, and a chunk that is all sea has none:
        // seed 7's origin is ocean, and it only ever had faces to
        // check because a cave carved an air pocket under the
        // seabed. Narrowing the caves took that away and the test
        // started reporting "the walk is broken" about a world that
        // was fine -- a guard that measured the cave frequency
        // without meaning to. It walks outward until it finds land.
        let mut found = 0usize;
        for pos in [
            ChunkPos::new(0, 0),
            ChunkPos::new(1, 0),
            ChunkPos::new(0, 1),
            ChunkPos::new(2, 2),
            ChunkPos::new(-3, 1),
            ChunkPos::new(5, -4),
        ] {
        let generator = WorldGen::new(seed);
        let chunk = generator.generate_chunk(pos);
        let at = |x: i32, y: i32, z: i32| -> BlockId {
            // Below the world is stone and above it is air, exactly
            // as `Neighbourhood::block` answers -- so no face is
            // expected on the floor of the world.
            if y < 0 {
                return primitive_shared::types::BLOCK_STONE;
            }
            if !(0..CHUNK_SIZE_X as i32).contains(&x)
                || !(0..CHUNK_SIZE_Y as i32).contains(&y)
                || !(0..CHUNK_SIZE_Z as i32).contains(&z)
            {
                return BLOCK_AIR;
            }
            chunk.blocks[Chunk::index(x as usize, y as usize, z as usize)]
        };
        let mesh = terrain_mesh(seed, pos);

        // How many quads of each direction cover each cell.
        let mut cover = vec![0u8; 6 * CHUNK_VOLUME];
        let cell_index = |face: usize, x: usize, y: usize, z: usize| {
            face * CHUNK_VOLUME + Chunk::index(x, y, z)
        };
        for (face, positions, _) in quads(&mesh) {
            let n = face_defs[face].normal_axis;
            let (a, b) = other_axes(n);
            let lo = |axis: usize| positions.iter().map(|p| p[axis]).fold(f32::MAX, f32::min);
            let hi = |axis: usize| positions.iter().map(|p| p[axis]).fold(f32::MIN, f32::max);
            // The cell a face belongs to sits behind it along its
            // normal: a +face at plane p is the top of cell p-1.
            // A face off the block grid is a partial block's -- a lip on
            // a generated slope (`worldgen::lips`) -- and this counts the
            // faces of whole cubes. Floored onto the grid it was counted
            // as a face of a cell it does not belong to.
            if lo(n).fract() != 0.0 {
                continue;
            }
            // **And a quad off the grid across its own plane is a
            // model's box, not a cube's face.** `push_box` grows every
            // model by `BITE` of a sixteenth past its cell, so a
            // boulder's underside runs 10.99875 .. 12.00125 -- and
            // truncated toward zero that starts at cell ten, which is
            // the cell *beside* the one it belongs to. The cell it
            // wrongly claimed then had two faces over it and this test
            // said the mesher drew one twice. It never found it until
            // the landforms' ground got its grain
            // (`worldgen::landforms::GRAIN_HEIGHT`) and put a boulder
            // beside an overhang; the mesh was right the whole time.
            if lo(a).fract() != 0.0 || hi(a).fract() != 0.0 || lo(b).fract() != 0.0 || hi(b).fract() != 0.0 {
                continue;
            }
            let plane = lo(n) as i32 - face_defs[face].corners[0][n] as i32;
            if !(0..CHUNK_SIZE_Y.max(CHUNK_SIZE_X) as i32).contains(&plane) {
                continue;
            }
            for ca in lo(a) as i32..hi(a) as i32 {
                for cb in lo(b) as i32..hi(b) as i32 {
                    let mut c = [0i32; 3];
                    c[n] = plane;
                    c[a] = ca;
                    c[b] = cb;
                    if c[0] < 0 || c[1] < 0 || c[2] < 0
                        || c[0] >= CHUNK_SIZE_X as i32
                        || c[1] >= CHUNK_SIZE_Y as i32
                        || c[2] >= CHUNK_SIZE_Z as i32
                    {
                        continue;
                    }
                    cover[cell_index(face, c[0] as usize, c[1] as usize, c[2] as usize)] += 1;
                }
            }
        }

        let mut checked = 0usize;
        for y in 0..CHUNK_SIZE_Y as i32 - 1 {
            for z in 1..CHUNK_SIZE_Z as i32 - 1 {
                for x in 1..CHUNK_SIZE_X as i32 - 1 {
                    let id = at(x, y, z);
                    if !is_opaque(id) || definition(id).shape != Shape::Cube {
                        continue;
                    }
                    for (face, def) in face_defs.iter().enumerate() {
                        let nb = def.neighbor;
                        if at(x + nb[0], y + nb[1], z + nb[2]) != BLOCK_AIR {
                            continue;
                        }
                        checked += 1;
                        let n = cover[cell_index(face, x as usize, y as usize, z as usize)];
                        assert_eq!(
                            n, 1,
                            "seed {seed}: face {face} of {} at ({x},{y},{z}) is drawn {n} times",
                            primitive_shared::types::block_name(id)
                        );
                    }
                }
            }
        }
        found = found.max(checked);
        if found > 50 {
            println!(
                "seed {seed}: {checked} faces at chunk {},{}, each drawn exactly once",
                pos.x, pos.z
            );
            break;
        }
        }
        assert!(found > 50, "seed {seed}: no chunk with land in six tries");
    }
}

/// The outward table and the face table agree, face by face.
#[test]
fn the_outward_table_is_the_face_table() {
    for (face, def) in faces().iter().enumerate() {
        let (axis, sign) = FACE_OUTWARD[face];
        assert_eq!(def.normal_axis, axis, "face {face}: axis");
        assert_eq!(def.neighbor[axis], sign, "face {face}: sign");
        assert!(def.neighbor.iter().filter(|c| **c != 0).count() == 1, "face {face}: one axis");
    }
}

/// Every cube face in the solid range sits in the group of the
/// direction it looks, and the groups tile the range in order.
///
/// The renderer leaves out whole groups by direction; a face filed
/// in the wrong group would vanish from one side of the world and
/// be shaded uselessly from the other. Both paths -- the merged
/// rectangles and the faces drawn as themselves -- have to file
/// correctly, so a generated chunk with both is what is checked.
#[test]
fn every_solid_face_is_filed_under_the_direction_it_looks() {
    for seed in [1337u32, 7, 2024] {
        // Chunk one for seed 7: its origin is open sea, which draws
        // a handful of polygons and says nothing about filing. See
        // `every_face_the_world_shows_is_drawn_exactly_once`, which
        // learned the same thing when the caves were narrowed.
        let at = if seed == 7 { ChunkPos::new(1, 0) } else { ChunkPos::new(0, 0) };
        let mesh = terrain_mesh(seed, at);
        let groups = mesh.solid_groups;
        assert!(groups.windows(2).all(|w| w[0] <= w[1]), "seed {seed}: groups out of order {groups:?}");
        assert_eq!(groups[6], mesh.solid_index_count, "seed {seed}: the last group ends the solid range");
        let mut filed = 0usize;
        for face in 0..6 {
            let range = &mesh.indices[groups[face] as usize..groups[face + 1] as usize];
            for (base, _) in polygons_in(range) {
                let looks = ((mesh.vertices[base].light() >> 10) & 7) as usize;
                assert_eq!(looks, face, "seed {seed}: a face looking {looks} filed under {face}");
                filed += 1;
            }
        }
        // Polygons, not cells: a merged chunk is a few hundred of
        // them, and the sparsest of the three is comfortably over
        // this.
        assert!(filed > 100, "seed {seed}: only {filed} faces filed -- the walk is broken");
    }
}

/// The corners of a unit rectangle in (u, v), for the triangulation
/// tests: A, B, C, D go round counter-clockwise.
fn rect_uv(w: u32, h: u32, points: &EdgePoints) -> Vec<(f32, f32)> {
    let mut uv = vec![(0.0, 0.0), (w as f32, 0.0), (w as f32, h as f32), (0.0, h as f32)];
    uv.extend(points.bottom.iter().map(|u| (*u as f32, 0.0)));
    uv.extend(points.top.iter().map(|u| (*u as f32, h as f32)));
    uv.extend(points.left.iter().map(|v| (0.0, *v as f32)));
    uv.extend(points.right.iter().map(|v| (w as f32, *v as f32)));
    uv
}

fn twice_signed_area(uv: &[(f32, f32)], tri: &[u32]) -> f32 {
    let (p, q, r) = (uv[tri[0] as usize], uv[tri[1] as usize], uv[tri[2] as usize]);
    (q.0 - p.0) * (r.1 - p.1) - (r.0 - p.0) * (q.1 - p.1)
}

/// A rectangle with points on its edges is exactly `points + 2`
/// triangles, every one of them with area, every one wound the
/// same way, together covering the rectangle once, and every
/// point a vertex of at least one of them.
///
/// Tried on every way of scattering points over the four edges of
/// small rectangles, including none on some edges and all on one,
/// because the construction has a special case for each of those
/// and the fan-from-a-corner it replaced fails precisely on the
/// points that share an edge with the apex.
#[test]
fn a_rectangle_with_corners_on_its_edges_is_points_plus_two_whole_triangles() {
    let mut checked = 0usize;
    for (w, h) in [(2u32, 1u32), (1, 2), (3, 3), (5, 2), (2, 5), (4, 4)] {
        // Every subset of the interior lattice points of each edge.
        let along_u: Vec<u32> = (1..w).collect();
        let along_v: Vec<u32> = (1..h).collect();
        let subsets = |of: &Vec<u32>| -> Vec<Vec<u32>> {
            (0..1u32 << of.len())
                .map(|mask| of.iter().enumerate().filter(|(i, _)| mask >> i & 1 == 1).map(|(_, x)| *x).collect())
                .collect()
        };
        for bottom in subsets(&along_u) {
            for top in subsets(&along_u) {
                for left in subsets(&along_v) {
                    for right in subsets(&along_v) {
                        let points = EdgePoints {
                            bottom: bottom.clone(),
                            top: top.clone(),
                            left: left.clone(),
                            right: right.clone(),
                        };
                        let uv = rect_uv(w, h, &points);
                        for ccw in [true, false] {
                            let mut out = Vec::new();
                            triangulate_edged_rect(&points, [0, 1, 2, 3], 4, ccw, &mut out);
                            let n = points.len();
                            assert_eq!(out.len(), 3 * (n + 2), "{w}x{h} {points:?}: triangle count");
                            assert!(out[..3].contains(&0), "{w}x{h} {points:?}: the first triangle names the base");
                            let mut covered = 0.0f32;
                            let mut used = vec![false; uv.len()];
                            for tri in out.chunks_exact(3) {
                                let area = twice_signed_area(&uv, tri);
                                assert!(
                                    if ccw { area > 0.0 } else { area < 0.0 },
                                    "{w}x{h} {points:?} ccw={ccw}: triangle {tri:?} has area {area}"
                                );
                                covered += area.abs();
                                for i in tri {
                                    used[*i as usize] = true;
                                }
                            }
                            assert_eq!(covered, 2.0 * (w * h) as f32, "{w}x{h} {points:?}: covers the rectangle once");
                            assert!(used.iter().all(|u| *u), "{w}x{h} {points:?}: a point is not a vertex of anything");
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 1000, "only {checked} cases -- the enumeration is broken");
}

/// Closing the T-junctions never draws a triangle without area: a
/// generated chunk's solid and leaf ranges hold no flat triangle.
///
/// A flat triangle is what a fan from the wrong apex produces, and
/// it is invisible on screen -- the crack it was meant to close
/// simply stays open. So the property is checked on the real mesh,
/// not only on the synthetic rectangles above.
#[test]
fn closing_the_t_junctions_never_draws_a_flat_triangle() {
    for seed in [1337u32, 7, 2024] {
        let mesh = terrain_mesh(seed, ChunkPos::new(0, 0));
        let indices = &mesh.indices[..mesh.leaf_end as usize];
        let mut with_points = 0usize;
        for tri in indices.chunks_exact(3) {
            let p = |i: usize| glam::Vec3::from(mesh.vertices[tri[i] as usize].position);
            let area = (p(1) - p(0)).cross(p(2) - p(0)).length();
            assert!(area > 1e-6, "seed {seed}: flat triangle {tri:?}");
        }
        // ...and the polygons are there to be checked: at least
        // one rectangle in the chunk took a point on its edge.
        for group in index_groups(&mesh) {
            with_points += polygons_in(group).iter().filter(|(_, count)| *count > 2).count();
        }
        assert!(with_points > 0, "seed {seed}: no rectangle had a corner on its edge -- the split is not running");
    }
}

/// Every polygon of a mesh as `(face, plane, vertices)`, the vertices
/// being every distinct one its triangles name, in world space plus
/// `shift`.
fn polygon_vertices(mesh: &MeshBuffers, shift: [f32; 3]) -> Vec<(usize, f32, Vec<[f32; 3]>)> {
    let face_defs = faces();
    let mut out = Vec::new();
    for group in index_groups(mesh) {
        let mut triangles = group.chunks_exact(3).peekable();
        while let Some(first) = triangles.next() {
            let mut base = *first.iter().min().unwrap() as usize;
            let mut top = *first.iter().max().unwrap() as usize;
            let mut named: std::collections::BTreeSet<usize> =
                first.iter().map(|i| *i as usize).collect();
            while let Some(next) = triangles.peek() {
                let low = *next.iter().min().unwrap() as usize;
                if low < base || low > top {
                    break;
                }
                base = base.min(low);
                top = top.max(*next.iter().max().unwrap() as usize);
                named.extend(next.iter().map(|i| *i as usize));
                triangles.next();
            }
            let face = ((mesh.vertices[base].light() >> 10) & 7) as usize;
            let n = face_defs[face].normal_axis;
            let verts: Vec<[f32; 3]> = named
                .iter()
                .map(|&i| {
                    let p = mesh.vertices[i].position;
                    [p[0] + shift[0], p[1] + shift[1], p[2] + shift[2]]
                })
                .collect();
            let plane = verts[0][n];
            out.push((face, plane, verts));
        }
    }
    out
}

/// The T-junctions between the polygons of `own` and the vertices of
/// `pool` (which should include `own`): a vertex of one polygon lying
/// strictly inside an edge of another on the same face and plane.
/// Each is reported as the edge and the vertex, in world space.
fn t_junctions(
    own: &[(usize, f32, Vec<[f32; 3]>)],
    pool: &[(usize, f32, Vec<[f32; 3]>)],
) -> Vec<String> {
    let face_defs = faces();
    let mut found = Vec::new();
    for (face, plane, verts) in own {
        let n = face_defs[*face].normal_axis;
        let (a, b) = other_axes(n);
        let lo = |axis: usize| verts.iter().map(|v| v[axis]).fold(f32::MAX, f32::min);
        let hi = |axis: usize| verts.iter().map(|v| v[axis]).fold(f32::MIN, f32::max);
        let (a0, a1, b0, b1) = (lo(a), hi(a), lo(b), hi(b));
        // The four sides, each as the sorted run of this polygon's
        // vertices lying on it; consecutive pairs are the edges.
        let mut edges: Vec<([f32; 3], [f32; 3])> = Vec::new();
        for (fixed_axis, fixed, run_axis) in [(b, b0, a), (b, b1, a), (a, a0, b), (a, a1, b)] {
            let mut on: Vec<[f32; 3]> =
                verts.iter().copied().filter(|v| (v[fixed_axis] - fixed).abs() < 1e-5).collect();
            on.sort_by(|p, q| p[run_axis].total_cmp(&q[run_axis]));
            for pair in on.windows(2) {
                edges.push((pair[0], pair[1]));
            }
        }
        for (other_face, other_plane, other_verts) in pool {
            if other_face != face || (other_plane - plane).abs() > 1e-5 {
                continue;
            }
            if std::ptr::eq(other_verts, verts) {
                continue;
            }
            for v in other_verts {
                // Outside this rectangle's box entirely: no edge to sit on.
                if v[a] < a0 - 1e-5 || v[a] > a1 + 1e-5 || v[b] < b0 - 1e-5 || v[b] > b1 + 1e-5 {
                    continue;
                }
                for (p, q) in &edges {
                    let run = if (p[a] - q[a]).abs() > 1e-5 { a } else { b };
                    let fixed = if run == a { b } else { a };
                    if (v[fixed] - p[fixed]).abs() > 1e-5 {
                        continue;
                    }
                    let (s0, s1) = (p[run].min(q[run]), q[run].max(p[run]));
                    if v[run] > s0 + 1e-5 && v[run] < s1 - 1e-5 {
                        found.push(format!(
                            "face {face} plane {plane}: vertex {v:?} inside edge {p:?}..{q:?}"
                        ));
                    }
                }
            }
        }
    }
    found
}

/// The T-junctions on the seams x = `size_x` and z = `size_z`, whatever
/// plane the two polygons are in: a vertex of `others` lying strictly
/// inside an edge of `polygons` that runs along a seam.
fn seam_t_junctions(
    polygons: &[(usize, f32, Vec<[f32; 3]>)],
    others: &[(usize, f32, Vec<[f32; 3]>)],
    size_x: f32,
    size_z: f32,
) -> Vec<String> {
    let on_seam = |v: &[f32; 3]| v[0] == size_x || v[2] == size_z;
    let points: Vec<[f32; 3]> = others.iter().flat_map(|(_, _, verts)| verts.iter().copied()).filter(on_seam).collect();
    let mut found = Vec::new();
    let face_defs = faces();
    for (face, _, verts) in polygons {
        // The rectangle's four sides as sorted runs of its vertices, the way
        // `t_junctions` takes them; consecutive pairs are its edges.
        let (a, b) = other_axes(face_defs[*face].normal_axis);
        let lo = |axis: usize| verts.iter().map(|v| v[axis]).fold(f32::MAX, f32::min);
        let hi = |axis: usize| verts.iter().map(|v| v[axis]).fold(f32::MIN, f32::max);
        let mut edges: Vec<([f32; 3], [f32; 3])> = Vec::new();
        for (fixed_axis, fixed, run_axis) in [(b, lo(b), a), (b, hi(b), a), (a, lo(a), b), (a, hi(a), b)] {
            let mut on: Vec<[f32; 3]> = verts.iter().copied().filter(|v| v[fixed_axis] == fixed).collect();
            on.sort_by(|p, q| p[run_axis].total_cmp(&q[run_axis]));
            for pair in on.windows(2) {
                edges.push((pair[0], pair[1]));
            }
        }
        for (p, q) in edges {
            for (axis, at) in [(0usize, size_x), (2usize, size_z)] {
                if p[axis] != at || q[axis] != at {
                    continue;
                }
                for v in &points {
                    if v[axis] != at {
                        continue;
                    }
                    // Colinear and strictly between, on a lattice line: the
                    // edge runs along one axis, so the other two must match.
                    let run = (0..3).find(|&k| p[k] != q[k]);
                    let Some(run) = run else { continue };
                    if (0..3).any(|k| k != run && v[k] != p[k]) {
                        continue;
                    }
                    if v[run] > p[run].min(q[run]) && v[run] < p[run].max(q[run]) {
                        found.push(format!("face {face}: vertex {v:?} inside seam edge {p:?}..{q:?}"));
                    }
                }
            }
        }
    }
    found
}

/// The mesh of a showcase chunk, built with its real neighbours.
fn showcase_mesh(cx: i32, cz: i32) -> MeshBuffers {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    let mut chunks = ChunkManager::new(9);
    for dx in -1..=1 {
        for dz in -1..=1 {
            chunks.insert(primitive_shared::showcase::generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
        }
    }
    let mut light = LightMap::new();
    for dx in -1..=1 {
        for dz in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(cx + dx, cz + dz));
        }
    }
    let pos = ChunkPos::new(cx, cz);
    let mut cache = Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut out = MeshBuffers::default();
    build_mesh(pos, &cache, &FaceLayers::empty_for_test(), &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    out
}

/// **No vertex of any polygon lies inside an edge of another**, on
/// the same face and plane -- within a chunk, and across the seam to
/// the chunk east and the chunk north. This is the T-junction
/// itself, found in the geometry rather than in a photograph: the
/// photograph counts the pixels a T-junction happens to leak, and
/// this names the edge.
///
/// Run over the test world, whose plots are one material each and
/// meet on the chunk seams -- the world the player photographed
/// dotted lines in -- and over natural terrain.
///
/// Only the polygons on the block lattice are looked at. A model --
/// a drying rack, a carcass, a tuft of grass -- is boxes at
/// sixteenths of a block, and its own faces meet each other in
/// T-junctions by construction (a post standing on a rail); they are
/// a few pixels wide, they never merge, and closing them is not what
/// the greedy merge is for. A terrain rectangle's corners, T-points
/// included, are whole blocks, so the sieve is exact.
#[test]
fn no_polygon_has_a_foreign_vertex_inside_its_edge() {
    let size_x = CHUNK_SIZE_X as f32;
    let size_z = CHUNK_SIZE_Z as f32;
    let on_lattice = |mesh: &MeshBuffers, shift: [f32; 3]| -> Vec<(usize, f32, Vec<[f32; 3]>)> {
        polygon_vertices(mesh, shift)
            .into_iter()
            .filter(|(_, _, verts)| verts.iter().all(|v| v.iter().all(|c| c.fract() == 0.0)))
            .collect()
    };
    let mut report = Vec::new();
    for (cx, cz) in [(2, 0), (2, 2), (1, 0), (0, 0), (-2, 2), (-1, 0)] {
        let own_mesh = showcase_mesh(cx, cz);
        let east = showcase_mesh(cx + 1, cz);
        let north = showcase_mesh(cx, cz + 1);
        let own = on_lattice(&own_mesh, [0.0, 0.0, 0.0]);
        let mut pool = own.clone();
        pool.extend(on_lattice(&east, [size_x, 0.0, 0.0]));
        pool.extend(on_lattice(&north, [0.0, 0.0, size_z]));
        let mut found = t_junctions(&own, &pool);
        found.truncate(6);
        if !found.is_empty() {
            report.push(format!("showcase chunk ({cx}, {cz}):\n  {}", found.join("\n  ")));
        }
    }
    // **Natural terrain, and against its neighbours.** This used
    // to hand `t_junctions` one chunk and itself, which asks only
    // half the question: `mark_corners` fills a lattice seventeen
    // cells wide -- a chunk's own -- so a rectangle that stops at
    // the seam cannot see the corner the neighbour puts on its
    // edge. Chosen because a bank crossing a chunk boundary is
    // exactly what a player standing under one is looking at, and
    // the sky behind it is what a crack there would show.
    for seed in [1337u32, 7] {
        for (cx, cz) in [(0, 0), (1, 0), (0, 1), (-1, 2), (3, -2)] {
            let own_mesh = terrain_mesh(seed, ChunkPos::new(cx, cz));
            let east = terrain_mesh(seed, ChunkPos::new(cx + 1, cz));
            let north = terrain_mesh(seed, ChunkPos::new(cx, cz + 1));
            let own = on_lattice(&own_mesh, [0.0, 0.0, 0.0]);
            let mut pool = own.clone();
            pool.extend(on_lattice(&east, [size_x, 0.0, 0.0]));
            pool.extend(on_lattice(&north, [0.0, 0.0, size_z]));
            let mut found = t_junctions(&own, &pool);
            let total = found.len();
            found.truncate(6);
            if !found.is_empty() {
                report.push(format!(
                    "terrain seed {seed} chunk ({cx}, {cz}), {total} of them:\n  {}",
                    found.join("\n  ")
                ));
            }
        }
    }
    assert!(report.is_empty(), "T-junctions left in the mesh:\n{}", report.join("\n"));
}

/// **No chunk puts a corner inside an edge of its neighbour's, at any pair
/// of detail levels**: a chunk and the chunks east and north of it, coarse
/// or not, in one plane or across planes.
///
/// "Старые трещины Т-стыков вернулись, в пещерах перед самым туманом":
/// the specks the T-junction cure closed came back where chunks are coarse.
/// With the owner's settings (twelve chunks drawn, the bands at twenty-four)
/// a mountain or a deep cave goes coarse at half the setting
/// (`lod::band_start`) -- twelve chunks, the edge of the fog. A coarse
/// chunk's rectangles ended where its *coarse* cells changed, and the chunk
/// next door closed its side of the seam from a prediction read off the
/// real cells (`Neighbourhood::seam_marks`): every coarse corner between two
/// real changes sat inside a rectangle's edge across the seam. Measured
/// before the fix, over these places: two coarse chunks side by side left
/// up to 76, a fine chunk beside a coarse one up to 6, and two full chunks
/// up to 6 -- a rectangle stopping for its corner shade, which no ring
/// signature says either.
#[test]
fn coarsening_a_chunk_puts_no_t_junction_on_its_seams() {
    let size_x = CHUNK_SIZE_X as f32;
    let size_z = CHUNK_SIZE_Z as f32;
    let on_lattice = |mesh: &MeshBuffers, shift: [f32; 3]| -> Vec<(usize, f32, Vec<[f32; 3]>)> {
        polygon_vertices(mesh, shift)
            .into_iter()
            .filter(|(_, _, verts)| verts.iter().all(|v| v.iter().all(|c| c.fract() == 0.0)))
            .collect()
    };
    let mut report = Vec::new();
    for seed in [1337u32, 7] {
        for (cx, cz) in [(0, 0), (1, 0), (-1, 2), (3, -2)] {
            for (own_level, their_level) in [(0u8, 0u8), (0, 1), (1, 0), (1, 1), (1, 2), (0, 2)] {
                let own = on_lattice(&terrain_mesh_at(seed, ChunkPos::new(cx, cz), own_level), [0.0, 0.0, 0.0]);
                let mut theirs =
                    on_lattice(&terrain_mesh_at(seed, ChunkPos::new(cx + 1, cz), their_level), [size_x, 0.0, 0.0]);
                theirs.extend(on_lattice(&terrain_mesh_at(seed, ChunkPos::new(cx, cz + 1), their_level), [0.0, 0.0, size_z]));
                // Both ways round, in one plane and across planes: a wall of
                // one chunk meeting the floor of the other along the seam is a
                // T-junction `t_junctions` (one face, one plane) cannot see.
                let mut found = seam_t_junctions(&own, &theirs, size_x, size_z);
                found.extend(seam_t_junctions(&theirs, &own, size_x, size_z));
                let total = found.len();
                found.truncate(4);
                if !found.is_empty() {
                    report.push(format!(
                        "seed {seed} chunk ({cx}, {cz}) at level {own_level} beside level {their_level}, {total} of them:\n  {}",
                        found.join("\n  ")
                    ));
                }
            }
        }
    }
    assert!(report.is_empty(), "T-junctions across a chunk seam:\n{}", report.join("\n"));
}

/// **A block that does not fill its cell puts no corner inside the
/// edge of another face** -- on any face, in any plane.
///
/// The dots the T-junction cure closed on whole cubes came back on
/// blocks that are not whole. A campfire is a quarter of a block
/// tall, so the top corners of its sides sit at y + 0.25 on the
/// lattice line where it meets the wall beside it, strictly inside
/// that wall's vertical edge; a dead player's pack does the same at
/// y + 0.5. That is a T-junction exactly like the ones the merge used
/// to make, and two things kept the cure from seeing it: `mark_corners`
/// is a lattice of whole blocks, and it only ever puts vertices into
/// *merged* rectangles -- a single wall face beside a fire is never
/// touched. Behind the crack is the fire's own floor, whose top face
/// the fire culls, so what shows through is the sky. Before `reach`
/// grew the two off the lattice this room had twenty such corners.
///
/// Counted over polygons whose corners all sit on the eighths of a
/// block, which is every face of the block lattice and every face a
/// part-height cube could put on it. A model's boxes are grown off
/// that grid by `BITE` and overlap what they touch rather than meet
/// it, which is what keeps them out of this and out of the report.
#[test]
fn a_part_height_block_puts_no_corner_inside_another_faces_edge() {
    use primitive_shared::types::{
        BLOCK_AIR, BLOCK_BACKPACK, BLOCK_BED, BLOCK_FIREPIT, BLOCK_PLANKS, BLOCK_STOOL,
        BLOCK_STRAW_BED, BLOCK_TABLE,
    };
    // A stone floor, a plank wall two blocks high along z = 8, and a
    // row against it: a hearth and a pack between plank blocks and
    // the furniture a room has in it (models, and the neighbours a
    // fire is really built beside), plus one table on its own.
    let row = [
        BLOCK_TABLE, BLOCK_PLANKS, BLOCK_BED, BLOCK_STOOL, BLOCK_STOOL, BLOCK_FIREPIT,
        BLOCK_PLANKS, BLOCK_BACKPACK, BLOCK_STRAW_BED, BLOCK_TABLE,
    ];
    let cache = super::plant_tests::cache_of(|x, y, z| {
        if y == 0 {
            return BLOCK_STONE;
        }
        if z == 8 && (1..=2).contains(&y) && (0..16).contains(&x) {
            return BLOCK_PLANKS;
        }
        if y == 1 && z == 7 && (3..3 + row.len() as i32).contains(&x) {
            return row[(x - 3) as usize];
        }
        if (x, y, z) == (6, 1, 4) {
            return BLOCK_TABLE;
        }
        BLOCK_AIR
    });
    let mesh = super::plant_tests::mesh_of(&cache);
    // The hearth and the pack are in the mesh at all -- their tops are
    // the one face at y 1.25 and the one at 1.5 -- or the count below
    // would pass on a room with nothing part-height left in it. **The
    // hearth is a fire pit**, the quarter-height cube a campfire was
    // until it became a ring of stones (`campfire_block`): a model is not
    // the part-height block this asks about.
    let tops_at = |height: f32| {
        polygon_vertices(&mesh, [0.0; 3])
            .iter()
            .filter(|(face, _, verts)| *face == 0 && verts.iter().all(|v| v[1] == height))
            .count()
    };
    assert_eq!(tops_at(1.25), 1, "the fixture's fire pit was not drawn");
    assert_eq!(tops_at(1.5), 1, "the fixture's pack was not drawn");
    let on_grid = |c: f32| (c * 8.0).fract() == 0.0;
    let polygons: Vec<_> = polygon_vertices(&mesh, [0.0; 3])
        .into_iter()
        .filter(|(_, _, verts)| verts.iter().all(|v| v.iter().all(|c| on_grid(*c))))
        .collect();
    let face_defs = faces();
    let mut found = Vec::new();
    for (index, (face, _, verts)) in polygons.iter().enumerate() {
        let (a, b) = other_axes(face_defs[*face].normal_axis);
        let lo = |axis: usize| verts.iter().map(|v| v[axis]).fold(f32::MAX, f32::min);
        let hi = |axis: usize| verts.iter().map(|v| v[axis]).fold(f32::MIN, f32::max);
        let mut edges: Vec<([f32; 3], [f32; 3], usize)> = Vec::new();
        for (fixed_axis, fixed, run_axis) in [(b, lo(b), a), (b, hi(b), a), (a, lo(a), b), (a, hi(a), b)] {
            let mut on: Vec<[f32; 3]> =
                verts.iter().copied().filter(|v| (v[fixed_axis] - fixed).abs() < 1e-5).collect();
            on.sort_by(|p, q| p[run_axis].total_cmp(&q[run_axis]));
            for pair in on.windows(2) {
                edges.push((pair[0], pair[1], run_axis));
            }
        }
        for (other, (other_face, _, other_verts)) in polygons.iter().enumerate() {
            if other == index {
                continue;
            }
            for v in other_verts {
                for (p, q, run) in &edges {
                    let beside = (0..3).filter(|axis| axis != run).all(|axis| (v[axis] - p[axis]).abs() < 1e-5);
                    let (s0, s1) = (p[*run].min(q[*run]), p[*run].max(q[*run]));
                    if beside && v[*run] > s0 + 1e-5 && v[*run] < s1 - 1e-5 {
                        found.push(format!(
                            "a corner of a face {other_face} polygon at {v:?} lies inside the edge {p:?}..{q:?} of a face {face} polygon"
                        ));
                    }
                }
            }
        }
    }
    let total = found.len();
    found.sort();
    found.dedup();
    found.truncate(8);
    assert!(
        found.is_empty(),
        "{total} corner(s) inside another face's edge, first of them:\n  {}",
        found.join("\n  ")
    );
}

/// What the direction groups are worth, and what knowing where the
/// faces actually are is worth on top of that.
///
/// ```text
/// cargo test -p primitive_client --lib what_the_face_groups_cost -- --ignored --nocapture
/// ```
///
/// `renderer::solid_ranges_facing` drops a group when the eye is on
/// the blind side of the slab it lives in. For x and z that slab is
/// the chunk's real sixteen blocks; for y it used to be the whole
/// sixty-four-block column of the world, so the two vertical groups
/// were sent from everywhere. This is the measurement that says how
/// much that cost -- and it is the one to re-run before touching
/// any of it, because the answer is a property of the terrain and
/// not of the code.
#[test]
#[ignore]
fn what_the_face_groups_cost() {
    use primitive_shared::types::CHUNK_SIZE_Y;
    let seed = 4242;
    let names = ["other", "+Y", "-Y", "+X", "-X", "+Z", "-Z"];
    let mut totals = [0u64; 7];
    let (mut sent_column, mut sent_measured, mut all) = (0u64, 0u64, 0u64);
    // A ring of chunks around the eye, the way a frame sees them,
    // with the eye at head height over the middle of it.
    let eye = [8.0f32, 46.0, 8.0];
    for cz in -3..=3 {
        for cx in -3..=3 {
            let pos = ChunkPos::new(cx, cz);
            let mesh = terrain_mesh(seed, pos);
            let mut from = 0u32;
            for (group, &end) in mesh.solid_groups.iter().enumerate() {
                totals[group] += (end - from) as u64;
                from = end;
            }
            all += mesh.solid_index_count as u64;
            let min = [cx as f32 * 16.0, 0.0, cz as f32 * 16.0];
            let count = |vertical: (f32, f32)| -> u64 {
                crate::engine::renderer::solid_ranges_facing(
                    eye,
                    min,
                    &mesh.solid_groups,
                    vertical,
                    None,
                )
                .iter()
                .map(|(a, b)| (b - a) as u64)
                .sum()
            };
            sent_column += count((0.0, CHUNK_SIZE_Y as f32));
            sent_measured += count((mesh.up_faces_from, mesh.down_faces_to));
        }
    }
    println!("total solid indices {all}");
    for (name, count) in names.iter().zip(totals) {
        println!("  {name:5} {count:8}  {:5.1}%", count as f64 * 100.0 / all as f64);
    }
    println!(
        "sent with y tested against the whole world column {sent_column} ({:.1}%)",
        sent_column as f64 * 100.0 / all as f64
    );
    println!(
        "sent with y tested against the faces themselves  {sent_measured} ({:.1}%)",
        sent_measured as f64 * 100.0 / all as f64
    );
}

fn terrain_mesh(seed: u32, pos: ChunkPos) -> MeshBuffers {
    terrain_mesh_at(seed, pos, 0)
}

/// `terrain_mesh` at a detail level (`lod::coarsen`), as the mesher worker
/// builds a chunk out in the coarse bands.
fn terrain_mesh_at(seed: u32, pos: ChunkPos, level: u8) -> MeshBuffers {
    let generator = WorldGen::new(seed);
    let mut chunks = ChunkManager::new(4);
    let mut light = LightMap::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            chunks.insert(generator.generate_chunk(ChunkPos::new(pos.x + dx, pos.z + dz)));
        }
    }
    for dz in -1..=1 {
        for dx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(pos.x + dx, pos.z + dz));
        }
    }
    let mut cache = Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    crate::engine::lod::coarsen(&mut cache, level, crate::engine::lod::Quality::Normal);
    let mut out = MeshBuffers::default();
    build_mesh(
        pos,
        &cache,
        &crate::engine::texture::FaceLayers::empty_for_test(),
        &generator,
        &mut out,
    );
    out
}

#[test]
fn a_merged_rectangle_tiles_its_texture_one_cell_at_a_time() {
    // The whole risk of the merge, in one assertion. A rectangle
    // four cells wide has to ask for four repeats of its picture,
    // along the axis it is actually four cells wide in. The sampler
    // is already `AddressMode::Repeat`, so the tiling itself is free
    // -- what is not free is asking for it on the right axis.
    let mut merged_anywhere = false;
    for seed in [1337u32, 7, 2024] {
        let mesh = terrain_mesh(seed, ChunkPos::new(0, 0));
        let mut widest = 1.0f32;
        for (face, positions, uvs) in grid_quads(&mesh) {
            let (u_axis, v_axis) = uv_axes(face);
            let du = span(uvs.iter().map(|uv| uv[0]));
            let dv = span(uvs.iter().map(|uv| uv[1]));
            covers(span(positions.iter().map(|p| p[u_axis])), du);
            covers(span(positions.iter().map(|p| p[v_axis])), dv);
            widest = widest.max(du).max(dv);
        }
        // **The merge is switched off** (see `MERGE_COPLANAR_FACES`,
        // which carries the measurement that switched it), so what this
        // asserts is the other half of that switch: without it every
        // face is one cell and the picture is mapped corner to corner.
        // Kept live rather than ignored, because the merging code is
        // still here waiting on the T-junction split and a test that
        // stops running is a test that stops being true.
        if MERGE_COPLANAR_FACES {
            // **Per seed this can legitimately be one.** The cutting
            // pass in `split_t_junctions` takes a rectangle apart
            // wherever an unevenly lit face beside it puts a corner
            // on its edge, and on a seed that is all crease and no
            // plain -- 2024 is one -- that is every rectangle. The
            // sanity check that the merge still *runs* is therefore
            // asked across the three seeds together, not of each.
            merged_anywhere |= widest > 1.0;
        } else {
            assert_eq!(
                widest, 1.0,
                "seed {seed}: a quad spans {widest} cells with the merge switched off"
            );
        }
    }
    // Whether the merge still *runs* is the flat roof's question --
    // `a_flat_roof_of_stone_is_one_rectangle_rather_than_two_hundred_and_fifty_six`
    // -- and not this one's: on natural terrain the cutting pass can
    // legitimately leave nothing merged on all three seeds, and this
    // test is about the texture on whatever did merge.
    let _ = merged_anywhere;
}

/// A rectangle may never be longer than the number it has to carry.
///
/// **The one place the mesher can outgrow its own vertex.** Terrain
/// generated from a seed never shows this: the ground merges along
/// x and z, and a chunk is only sixteen cells across either way. The
/// four sideways face directions grow their rectangles along *y*,
/// where a chunk is sixty-four, and `Vertex::uv` holds five bits.
/// A shaft cut through solid rock offers a sixty-cell run, and
/// before `MAX_RUN` existed it was emitted whole and then silently
/// clamped to thirty-one -- a wall wearing thirty-one tiles of
/// picture stretched over sixty blocks, and out of step with every
/// unmerged face beside it.
#[test]
fn a_shaft_through_solid_rock_is_split_where_the_vertex_runs_out_of_bits() {
    let pos = ChunkPos::new(0, 0);
    let mut chunks = ChunkManager::new(4);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let mut blocks = vec![BLOCK_STONE; CHUNK_VOLUME];
            // Sealed top and bottom, so the shaft is dark and every
            // cell of its wall agrees about light -- which is what
            // lets the run get long enough to be the point.
            if (dx, dz) == (0, 0) {
                for y in 1..CHUNK_SIZE_Y - 1 {
                    blocks[Chunk::index(8, y, 8)] = BLOCK_AIR;
                }
            }
            chunks.insert(Chunk {
                pos: ChunkPos::new(pos.x + dx, pos.z + dz),
                blocks,
            });
        }
    }
    let mut light = LightMap::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(pos.x + dx, pos.z + dz));
        }
    }
    let mut cache = Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = MeshBuffers::default();
    build_mesh(
        pos,
        &cache,
        &crate::engine::texture::FaceLayers::empty_for_test(),
        &WorldGen::new(1),
        &mut mesh,
    );

    let mut tallest = 0.0f32;
    for (face, positions, uvs) in quads(&mesh) {
        let (u_axis, v_axis) = uv_axes(face);
        let du = span(uvs.iter().map(|uv| uv[0]));
        let dv = span(uvs.iter().map(|uv| uv[1]));
        assert!(
            du <= MAX_RUN as f32 && dv <= MAX_RUN as f32,
            "face {face} asks for {du} x {dv} cells, which does not fit in five bits"
        );
        // ...and the coordinate still covers exactly the blocks the
        // quad is drawn over. A cap that shortened the picture
        // instead of the rectangle would pass the line above.
        covers(span(positions.iter().map(|p| p[u_axis])), du);
        covers(span(positions.iter().map(|p| p[v_axis])), dv);
        if face >= 2 {
            tallest = tallest.max(span(positions.iter().map(|p| p[1])));
        }
    }
    // **The merge is switched off** (see `MERGE_COPLANAR_FACES`,
    // which carries the measurement that switched it), so what this
    // asserts is the other half of that switch: without it every
    // face is one cell and the picture is mapped corner to corner.
    // Kept live rather than ignored, because the merging code is
    // still here waiting on the T-junction split and a test that
    // stops running is a test that stops being true.
    if MERGE_COPLANAR_FACES {
        covers(tallest, MAX_RUN as f32);
        assert!(
            tallest >= MAX_RUN as f32,
            "the shaft wall never reached the cap, so nothing was tested"
        );
    } else {
        assert_eq!(
            tallest, 1.0,
            "a shaft wall is {tallest} cells tall with the merge switched off"
        );
    }
}

/// The merge and the sampler live in different files and only work
/// together.
///
/// A merged rectangle's coordinate runs past 1.0 and means *tile the
/// picture this many times*; under `ClampToEdge` the same number
/// means *show the last texel column for the rest of the quad*. That
/// is not a subtle difference -- it is the dark bands across a
/// meadow a player sent a photograph of.
#[test]
fn merging_faces_is_only_legible_because_the_block_sampler_repeats() {
    assert!(
        !MERGE_COPLANAR_FACES
            || crate::engine::texture::BLOCK_ADDRESS_MODE == wgpu::AddressMode::Repeat,
        "coplanar faces are merged, so the block sampler has to tile past 1.0"
    );
}

#[test]
fn no_two_rectangles_cover_the_same_cell() {
    // The greedy pass clears every cell of a rectangle as it emits
    // it. If it ever stopped, the overlap would be two coplanar
    // depth-writing quads in the same place, which is the flicker
    // that reads as a driver fault rather than as a mesher one.
    for seed in [1337u32, 7, 2024] {
        let mesh = terrain_mesh(seed, ChunkPos::new(0, 0));
        let mut seen = std::collections::HashSet::new();
        for (face, positions, _) in grid_quads(&mesh) {
            let normal_axis = normal_axis_of(face);
            let (axis_a, axis_b) = other_axes(normal_axis);
            let lowest = |axis: usize| {
                positions.iter().map(|p| p[axis]).fold(f32::MAX, f32::min).round() as i32
            };
            let plane = lowest(normal_axis);
            let (a0, b0) = (lowest(axis_a), lowest(axis_b));
            let width = span(positions.iter().map(|p| p[axis_a])).round().max(1.0) as i32;
            let height = span(positions.iter().map(|p| p[axis_b])).round().max(1.0) as i32;
            for da in 0..width {
                for db in 0..height {
                    assert!(
                        seen.insert((face, plane, a0 + da, b0 + db)),
                        "seed {seed}: two quads cover face {face} plane {plane} cell ({}, {})",
                        a0 + da,
                        b0 + db
                    );
                }
            }
        }
    }
}

#[test]
fn a_flat_roof_of_stone_is_one_rectangle_rather_than_two_hundred_and_fifty_six() {
    // The best case, stated as a number. If this comes back as 256
    // the merge has stopped running; if it comes back as sixteen the
    // greedy pass has stopped growing rectangles along its second
    // axis, which is the half of it that is easy to lose.
    let pos = ChunkPos::new(0, 0);
    let mut chunks = ChunkManager::new(4);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for y in 0..=20 {
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        blocks[Chunk::index(lx, y, lz)] = BLOCK_STONE;
                    }
                }
            }
            chunks.insert(Chunk {
                pos: ChunkPos::new(pos.x + dx, pos.z + dz),
                blocks,
            });
        }
    }
    let mut light = LightMap::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(pos.x + dx, pos.z + dz));
        }
    }
    let mut cache = Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = MeshBuffers::default();
    build_mesh(
        pos,
        &cache,
        &crate::engine::texture::FaceLayers::empty_for_test(),
        &WorldGen::new(1),
        &mut mesh,
    );

    // Both halves of the switch are asserted, so that flipping it
    // for a measurement cannot pass silently: with the merge off
    // every face is one cell and the picture is mapped corner to
    // corner.
    let tops: Vec<_> = quads(&mesh).into_iter().filter(|(face, _, _)| *face == 0).collect();
    if !MERGE_COPLANAR_FACES {
        assert_eq!(
            tops.len(),
            CHUNK_SIZE_X * CHUNK_SIZE_Z,
            "with the merge off a flat roof is one quad per cell"
        );
        return;
    }
    // One rectangle: nothing on a flat stone roof with flat stone
    // neighbours is lit unevenly, so nothing is drawn outside the
    // merge and there is no corner anywhere for the cutting pass to
    // find. Sixteen coming back here means the greedy pass has
    // stopped growing along its second axis; two hundred and
    // fifty-six means the merge has stopped running.
    assert_eq!(tops.len(), 1, "the roof should be one rectangle");
    let (_, positions, uvs) = tops[0];
    covers(span(positions.iter().map(|p| p[0])), CHUNK_SIZE_X as f32);
    covers(span(positions.iter().map(|p| p[2])), CHUNK_SIZE_Z as f32);
    assert_eq!(span(uvs.iter().map(|uv| uv[0])), CHUNK_SIZE_X as f32);
    assert_eq!(span(uvs.iter().map(|uv| uv[1])), CHUNK_SIZE_Z as f32);
}

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn bench_merge_reduction() {
    for seed in [1337u32, 7, 2024] {
        let mesh = terrain_mesh(seed, ChunkPos::new(0, 0));
        let drawn = quads(&mesh);
        let cells: usize = drawn
            .iter()
            .map(|(face, positions, _)| {
                let (axis_a, axis_b) = other_axes(normal_axis_of(*face));
                let width = span(positions.iter().map(|p| p[axis_a])).round().max(1.0);
                let height = span(positions.iter().map(|p| p[axis_b])).round().max(1.0);
                (width * height) as usize
            })
            .sum();
        println!(
            "seed {seed}: {cells} faces drawn as {} quads ({:+.0}%), {} vertices",
            drawn.len(),
            (drawn.len() as f32 / cells.max(1) as f32 - 1.0) * 100.0,
            mesh.vertices.len(),
        );
    }
}
