use super::*;

/// A piece of branch with the given joins, as quads.
fn branch_quads(width: u8, joins: [Option<u8>; 6]) -> Vec<[[f32; 3]; 4]> {
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    branch_block(
        [0.0; 3],
        primitive_shared::types::branch(width),
        (joins, ALONE),
        &layers,
        0xFF,
        &mut vertices,
        &mut indices,
    );
    vertices
        .chunks_exact(4)
        .map(|q| [q[0].position, q[1].position, q[2].position, q[3].position])
        .collect()
}

#[test]
fn a_piece_of_branch_is_as_wide_as_it_says_and_stays_in_its_cell() {
    // A trunk joined above and below: one post, floor to ceiling, as
    // wide as the variant and centred -- the property the taper is
    // drawn with. Everything inside the cell, give or take the bite.
    let slack = 2.0 * BITE / 16.0;
    for width in (2..=16).step_by(2) {
        let quads = branch_quads(width, [Some(width), Some(width), None, None, None, None]);
        let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
        for corner in quads.iter().flatten() {
            for v in corner {
                assert!((-slack..=1.0 + slack).contains(v), "a {width}-wide piece leaves its cell");
            }
            min_x = min_x.min(corner[0]);
            max_x = max_x.max(corner[0]);
        }
        let drawn = (max_x - min_x) * 16.0;
        assert!(
            (drawn - width as f32).abs() < 0.1,
            "a piece {width} sixteenths wide is drawn {drawn} wide"
        );
    }
}

#[test]
fn a_piece_of_branch_reaches_the_face_it_is_joined_through_and_no_other() {
    // An arm to +X reaches the cell's +X face; nothing reaches the
    // faces with no wood behind them, or a lone twig would be joined
    // to the air.
    let quads = branch_quads(8, [Some(8), Some(8), Some(4), None, None, None]);
    let reach = |axis: usize, f: fn(f32, f32) -> f32, start: f32| {
        quads.iter().flatten().map(|c| c[axis]).fold(start, f)
    };
    assert!((reach(0, f32::max, f32::MIN) - 1.0).abs() < 0.01, "the arm to +X stops short");
    assert!(reach(0, f32::min, f32::MAX) > 0.2, "a piece with nothing at -X reaches it");
    assert!(reach(2, f32::max, f32::MIN) < 0.8, "a piece with nothing at +Z reaches it");
    // ...and the arm is the thinner of the two, so the halves meet.
    let arm_top = quads
        .iter()
        .flatten()
        .filter(|c| c[0] > 0.9)
        .map(|c| c[1])
        .fold(f32::MIN, f32::max);
    assert!((arm_top * 16.0 - 10.0).abs() < 0.1, "a join to a 4-wide piece is {} tall", arm_top * 16.0 - 6.0);
}

#[test]
fn a_trunk_draws_no_faces_inside_the_wood_it_runs_into() {
    // A straight run of trunk joined above and below by pieces as
    // thick: four sides and no ends. The ends were two of every six
    // quads of a trunk and could never be seen.
    let quads = branch_quads(12, [Some(12), Some(16), None, None, None, None]);
    assert_eq!(quads.len(), 4, "a trunk inside a trunk drew {} quads", quads.len());
    // ...and the top of a trunk under a thinner piece keeps its ring.
    let quads = branch_quads(12, [Some(6), Some(12), None, None, None, None]);
    assert_eq!(quads.len(), 5, "the step from twelve to six has no ring of cut wood");
}

/// Whether a line straight along z through `(x, y)` meets a solid
/// triangle of `mesh` between `z0` and `z1`.
fn solid_along_z(mesh: &MeshBuffers, (x, y): (f32, f32), (z0, z1): (f32, f32)) -> bool {
    mesh.indices[..mesh.solid_index_count as usize].chunks_exact(3).any(|triangle| {
        let p: Vec<[f32; 3]> = triangle.iter().map(|&i| mesh.vertices[i as usize].position).collect();
        if p.iter().any(|c| !(z0..=z1).contains(&c[2])) {
            return false;
        }
        let side = |a: [f32; 3], b: [f32; 3]| (x - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (y - b[1]);
        let d = [side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0])];
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        area.abs() > 1e-6 && (d.iter().all(|v| *v >= 0.0) || d.iter().all(|v| *v <= 0.0))
    })
}

#[test]
fn two_columns_of_trunk_leave_no_hole_in_the_seam_between_them() {
    // **"деревья странные"**: a trunk two cells wide, each column a post
    // twelve sixteenths across, had a slit of sky at every block where
    // the arms between the columns stopped short of their cells' floors
    // and ceilings. Looked through along z at the seam, just under and
    // just over each boundary between two pieces, the wood has to be
    // there.
    use super::transparency_tests::{cache_of, mesh_of};
    use primitive_shared::types::{branch, BLOCK_AIR, BLOCK_STONE};
    let mesh = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
        _ if y < 10 => BLOCK_STONE,
        (5 | 6, 10..=13, 5) => branch(12),
        _ => BLOCK_AIR,
    }));
    for seam in [5.97, 6.03] {
        for y in [10.03, 10.97, 11.03, 11.97, 12.03, 12.97, 13.03] {
            assert!(solid_along_z(&mesh, (seam, y), (5.0, 6.0)), "the seam between the columns is open at x {seam}, y {y}");
        }
    }
}

#[test]
fn a_stem_under_leaves_runs_up_into_them() {
    // The other picture: a sapling's stem ending a third of a block under
    // the cube of leaves it holds up.
    use super::transparency_tests::{cache_of, mesh_of};
    use primitive_shared::types::{branch, BLOCK_AIR, BLOCK_LEAVES, BLOCK_STONE};
    let mesh = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
        _ if y < 10 => BLOCK_STONE,
        (5, 10, 5) => branch(4),
        (5, 11, 5) => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    }));
    let top = mesh.indices[..mesh.solid_index_count as usize]
        .iter()
        .map(|&i| mesh.vertices[i as usize].position)
        .filter(|p| p[0] > 5.0 && p[0] < 6.0 && p[2] > 5.0 && p[2] < 6.0)
        .map(|p| p[1])
        .fold(f32::MIN, f32::max);
    assert!(top > 10.99, "the stem stops at {top}, under the leaves it holds");
}

#[test]
fn a_piece_of_branch_hides_no_face_of_its_neighbours() {
    // A bough is a post in a cell of air: covered as a cube, the leaves
    // round a trunk lost the faces towards it and the grass under a
    // sapling was a hole to the sky.
    for width in (2..=16).step_by(2) {
        assert_eq!(cover_of(primitive_shared::types::branch(width)), 0, "a {width}-wide piece covers");
    }
}

#[test]
fn a_set_down_jug_has_an_opening_and_stays_inside_its_row() {
    // **The first jug model had no mouth**: its comment promised a lip
    // and it drew a solid neck, so looking down at a jug showed a flat
    // clay top. Asked as geometry: whatever horizontal surface covers
    // the middle of the cell has to be well below the rim.
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    jug_block(
        [0.0; 3],
        primitive_shared::types::BLOCK_JUG,
        &layers,
        0xFF,
        &mut vertices,
        &mut indices,
    );
    let centre = (0.5f32, 0.5f32);
    let mut highest_over_centre = f32::MIN;
    for triangle in indices.chunks_exact(3) {
        let p: Vec<[f32; 3]> = triangle.iter().map(|&i| vertices[i as usize].position).collect();
        let flat = (p[0][1] - p[1][1]).abs() < 1e-5 && (p[0][1] - p[2][1]).abs() < 1e-5;
        if !flat {
            continue;
        }
        let side = |a: [f32; 3], b: [f32; 3]| {
            (centre.0 - b[0]) * (a[2] - b[2]) - (a[0] - b[0]) * (centre.1 - b[2])
        };
        let d = [side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0])];
        let outside = d.iter().any(|v| *v < -1e-6) && d.iter().any(|v| *v > 1e-6);
        if !outside {
            highest_over_centre = highest_over_centre.max(p[0][1]);
        }
    }
    assert!(
        highest_over_centre < 9.0 / 16.0,
        "the middle of the jug is covered at {} sixteenths -- it has no mouth",
        highest_over_centre * 16.0
    );
    // ...and the whole model is inside its cell and no taller than the
    // five eighths its table row tells the collider.
    let slack = 2.0 * BITE / 16.0;
    for vertex in &vertices {
        let [x, y, z] = vertex.position;
        assert!((-slack..=1.0 + slack).contains(&x) && (-slack..=1.0 + slack).contains(&z));
        assert!(
            (-slack..=10.0 / 16.0 + slack).contains(&y),
            "the jug rises to {} sixteenths",
            y * 16.0
        );
    }
}

#[test]
fn a_model_standing_in_a_cell_never_hides_the_ground_under_it() {
    // A model that draws less than its cell's floor must not be read
    // as a layer, or the top of the block under it is culled and the
    // sky shows through the ground round its feet.
    use primitive_shared::body::Water;
    use primitive_shared::types::{barrel_of, BARREL_JUGS, BLOCK_JUG};
    assert_eq!(cover_of(BLOCK_JUG), 0, "a jug hides the ground it stands on");
    for kind in [Water::Fresh, Water::Standing, Water::Salt] {
        for jugs in 0..=BARREL_JUGS {
            assert_eq!(
                cover_of(barrel_of(kind, jugs)),
                0,
                "a barrel of {kind:?} x{jugs} hides the ground it stands on"
            );
        }
    }
}
