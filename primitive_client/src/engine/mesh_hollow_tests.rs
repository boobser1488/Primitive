//! **A hollow log wears a lying log's bark, texel for texel.**
//!
//! "the hollow birch log's flank does not look like a lying birch log": the
//! tube is drawn by its own model (`hollow_log_block`), and a lying log by the
//! cube path with its quarter turn (`axis_uv_turn`), so nothing but this says
//! the two put the same piece of the same picture at the same place.

use super::plant_tests::{cache_of, mesh_of};
use super::*;
use primitive_shared::types::{oriented, Axis, BLOCK_AIR, BLOCK_BIRCH_LOG, BLOCK_LOG};

const AT: (i32, i32, i32) = (4, 10, 4);

/// The world face a vertex was emitted for.
fn face_of(v: &Vertex) -> usize {
    ((v.packed >> 10) & 7) as usize
}

/// Every vertex of a mesh of `block` alone at [`AT`], with its position
/// relative to the cell's corner.
fn alone(block: BlockId) -> Vec<([f32; 3], usize, [f32; 2])> {
    let cache = cache_of(|x, y, z| if (x, y, z) == AT { block } else { BLOCK_AIR });
    let mesh = mesh_of(&cache);
    mesh.vertices
        .iter()
        .map(|v| {
            let p = [v.position[0] - AT.0 as f32, v.position[1] - AT.1 as f32, v.position[2] - AT.2 as f32];
            (p, face_of(v), v.uv())
        })
        .collect()
}

/// The axis a face looks along, and which side of the cell it is on.
fn plane_of(face: usize) -> (usize, f32) {
    match face {
        0 => (1, 1.0),
        1 => (1, 0.0),
        2 => (0, 1.0),
        3 => (0, 0.0),
        4 => (2, 1.0),
        _ => (2, 0.0),
    }
}

/// The picture coordinate a lying log's face puts at a point of its plane:
/// the face's own corners, read as an affine map of the two in-plane axes.
fn lying_uv_at(corners: &[([f32; 3], usize, [f32; 2])], face: usize, p: [f32; 3]) -> [f32; 2] {
    let (normal, _) = plane_of(face);
    let (a, b) = match normal {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    // Three corners that are not on a line: one, and the two that differ from
    // it along exactly one of the in-plane axes.
    let origin = corners[0];
    let along = |axis: usize| {
        corners
            .iter()
            .find(|c| (c.0[axis] - origin.0[axis]).abs() > 0.5 && (c.0[a + b - axis] - origin.0[a + b - axis]).abs() < 0.01)
            .copied()
            .expect("a face with a corner along each axis")
    };
    let (ca, cb) = (along(a), along(b));
    let (da, db) = (ca.0[a] - origin.0[a], cb.0[b] - origin.0[b]);
    let ta = (p[a] - origin.0[a]) / da;
    let tb = (p[b] - origin.0[b]) / db;
    [0, 1].map(|k| origin.2[k] + ta * (ca.2[k] - origin.2[k]) + tb * (cb.2[k] - origin.2[k]))
}

#[test]
fn a_hollow_logs_bark_and_ends_are_a_lying_logs_of_the_same_wood_texel_for_texel() {
    for log in [BLOCK_LOG, BLOCK_BIRCH_LOG] {
        for axis in [Axis::X, Axis::Z] {
            let lying = alone(oriented(log, axis));
            let hollow = alone(primitive_shared::hollow::hollow_log(log, axis).expect("a hollow log of the wood"));
            for face in 0..6 {
                let (normal, side) = plane_of(face);
                let corners: Vec<_> = lying.iter().filter(|v| v.1 == face).copied().collect();
                assert_eq!(corners.len(), 4, "a lying log along {axis:?} drew face {face} as {} corners", corners.len());
                // The hollow log's corners on the cell's own face in that
                // plane: its outer bark and its end rings, not its inside.
                let outer: Vec<_> = hollow.iter().filter(|v| v.1 == face && (v.0[normal] - side).abs() < 0.01).copied().collect();
                assert!(!outer.is_empty(), "a hollow log along {axis:?} drew nothing of face {face}");
                for (p, _, uv) in outer {
                    let want = lying_uv_at(&corners, face, p);
                    // The box's hair (`BITE`) and the fine coordinate's 256ths
                    // are all the slack. **Not modulo a picture**: a corner of
                    // a cell is at nought or one, and a picture turned half
                    // round puts nought where one was -- the same number
                    // modulo one, which is how the first version of this
                    // passed a flank turned the wrong way.
                    let off = [0, 1].map(|k| (uv[k] - want[k]).abs());
                    assert!(
                        off[0] < 0.01 && off[1] < 0.01,
                        "{} hollow log along {axis:?}, face {face} at {p:?}: wears {uv:?} where a lying log wears {want:?}",
                        primitive_shared::types::block_name(log)
                    );
                }
            }
        }
    }
}
