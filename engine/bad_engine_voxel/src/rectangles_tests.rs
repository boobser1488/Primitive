use super::*;

/// The corners of a unit rectangle in (u, v), for the triangulation
/// tests: A, B, C, D go round counter-clockwise.
fn rect_uv(w: u32, h: u32, points: &EdgePoints) -> Vec<(f32, f32)> {
    let mut uv = vec![
        (0.0, 0.0),
        (w as f32, 0.0),
        (w as f32, h as f32),
        (0.0, h as f32),
    ];
    uv.extend(points.bottom.iter().map(|u| (*u as f32, 0.0)));
    uv.extend(points.top.iter().map(|u| (*u as f32, h as f32)));
    uv.extend(points.left.iter().map(|v| (0.0, *v as f32)));
    uv.extend(points.right.iter().map(|v| (w as f32, *v as f32)));
    uv
}

fn twice_signed_area(uv: &[(f32, f32)], tri: &[u32]) -> f32 {
    let (p, q, r) = (
        uv[tri[0] as usize],
        uv[tri[1] as usize],
        uv[tri[2] as usize],
    );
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
                .map(|mask| {
                    of.iter()
                        .enumerate()
                        .filter(|(i, _)| mask >> i & 1 == 1)
                        .map(|(_, x)| *x)
                        .collect()
                })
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
                            assert_eq!(
                                out.len(),
                                3 * (n + 2),
                                "{w}x{h} {points:?}: triangle count"
                            );
                            assert!(
                                out[..3].contains(&0),
                                "{w}x{h} {points:?}: the first triangle names the base"
                            );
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
                            assert_eq!(
                                covered,
                                2.0 * (w * h) as f32,
                                "{w}x{h} {points:?}: covers the rectangle once"
                            );
                            assert!(
                                used.iter().all(|u| *u),
                                "{w}x{h} {points:?}: a point is not a vertex of anything"
                            );
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(
        checked > 1000,
        "only {checked} cases -- the enumeration is broken"
    );
}
