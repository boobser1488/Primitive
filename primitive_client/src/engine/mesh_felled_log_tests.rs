//! **The last frame of a felled tree is the mesh of its logs.** The picture
//! of a fall (`logic::tree_fall`) hands over to the chunk mesh on one frame,
//! and nothing may move, turn or change picture when it does: every face of
//! every laid log, in the fall's last pose, is a face the mesher draws for
//! that log -- the same corners, the same texture coordinates, the same
//! layer, the same face, the same shade.

use super::transparency_tests::{cache_of, mesh_of};
use super::*;
use primitive_shared::fall::{TreeFall, FALL_SECONDS};
use primitive_shared::types::{oriented, Axis, BLOCK_BIRCH_LOG, BLOCK_LOG, BLOCK_STONE};

/// What two drawings of one face have to agree on: where each corner is, its
/// texture coordinates and its layer, which face it is and whether it is
/// shaded as a cell. Not the light, which the frame samples and the mesher
/// smooths; and the corners in any order, which is the winding's business.
fn faces_of(vertices: &[Vertex], cell: (i32, i32, i32)) -> Vec<Vec<([i32; 3], u32, u32)>> {
    let inside = |p: [f32; 3]| {
        (0..3).all(|a| {
            let lo = [cell.0, cell.1, cell.2][a] as f32;
            p[a] >= lo - 1e-4 && p[a] <= lo + 1.0 + 1e-4
        })
    };
    let mut faces: Vec<Vec<([i32; 3], u32, u32)>> = vertices
        .chunks_exact(4)
        .filter(|quad| quad.iter().all(|v| inside(v.position)))
        .map(|quad| {
            let mut corners: Vec<([i32; 3], u32, u32)> = quad
                .iter()
                .map(|v| {
                    let at = v.position.map(|c| (c * 1024.0).round() as i32);
                    // Everything over the light: the face, the shade bit, the
                    // layer, the tint.
                    (at, v.uv, v.packed >> 10)
                })
                .collect();
            corners.sort();
            corners
        })
        .collect();
    faces.sort();
    faces
}

#[test]
fn the_last_frame_of_a_felled_log_is_the_face_for_face_mesh_the_world_draws_of_it() {
    for (wood, axis, toward) in [
        (BLOCK_LOG, Axis::X, (1i8, 0i8)),
        (BLOCK_LOG, Axis::Z, (0, -1)),
        (BLOCK_BIRCH_LOG, Axis::X, (-1, 0)),
        (BLOCK_BIRCH_LOG, Axis::Z, (0, 1)),
    ] {
        let log = oriented(wood, axis);
        let at = (8, 6, 8);
        // A log alone in the air over a stone floor, so the mesher draws all
        // six of its faces and culls none.
        let cache = cache_of(|x, y, z| {
            if (x, y, z) == at {
                log
            } else if y < 4 {
                BLOCK_STONE
            } else {
                BLOCK_AIR
            }
        });
        let mesh = mesh_of(&cache);
        let world = faces_of(&mesh.vertices, at);
        assert_eq!(world.len(), 6, "the mesher drew {} faces of a log in the air", world.len());

        let fall = TreeFall {
            stump: (at.0 - i32::from(toward.0) * 3, at.1, at.2 - i32::from(toward.1) * 3),
            toward,
            drop: 0,
            laid: vec![(at, log)],
            falling: Vec::new(),
        };
        let mut falls = crate::logic::tree_fall::TreeFalls::default();
        let started = std::time::Instant::now();
        falls.start(fall, started, |_, _| 0, |_| None);
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        falls.build_into(
            started + std::time::Duration::from_secs_f32(FALL_SECONDS),
            glam::Vec3::ZERO,
            &FaceLayers::empty_for_test(),
            &primitive_shared::lighting::LightMap::new(),
            &mut vertices,
            &mut indices,
        );
        let drawn = faces_of(&vertices, at);
        assert_eq!(drawn, world, "the last frame of a {} log falling {toward:?} is not the log the world draws", primitive_shared::types::block_name(log));
    }
}
