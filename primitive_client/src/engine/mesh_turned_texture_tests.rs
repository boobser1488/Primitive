use super::*;
use primitive_shared::types::{texture_turns, BLOCK_GRASS, BLOCK_LOG, BLOCK_STONE};

/// The four corners a face is mapped with.
fn corners_of(face: usize, turn: u32) -> Vec<[i32; 2]> {
    let face_defs = faces();
    let mut out: Vec<[i32; 2]> = face_defs[face]
        .corners
        .iter()
        .map(|c| {
            let uv = turned_uv(face_uv(face, *c), turn);
            [uv[0] as i32, uv[1] as i32]
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_turn_still_fits_the_two_bits_the_vertex_has() {
    // The whole reason rotation is free. If a turn ever produced a
    // coordinate that was not 0 or 1, the packing would silently
    // round it and the texture would come out mapped to a corner.
    for face in 0..6 {
        for turn in 0..8 {
            for corner in faces()[face].corners.iter() {
                let uv = turned_uv(face_uv(face, *corner), turn);
                for component in uv {
                    assert!(
                        component == 0.0 || component == 1.0,
                        "face {face} turn {turn} produced {uv:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_turn_still_covers_the_whole_texture_exactly_once() {
    // A rotation is a permutation of the four corners, so it has to
    // stay one: a turn that mapped two corners to the same place
    // would fold the texture over itself.
    for face in 0..6 {
        let straight = corners_of(face, 0);
        for turn in 1..4 {
            let turned = corners_of(face, turn);
            assert_eq!(turned.len(), 4);
            assert_eq!(
                turned, straight,
                "face {face} turn {turn} does not cover the same four corners"
            );
        }
    }
}

#[test]
fn four_quarter_turns_come_back_to_where_they_started() {
    let uv = [1.0, 0.0];
    let once = turned_uv(uv, 1);
    assert_ne!(once, uv, "a quarter turn did nothing");
    assert_eq!(turned_uv(turned_uv(turned_uv(once, 1), 1), 1), uv);
    // ...and the count wraps rather than running off the end.
    assert_eq!(turned_uv(uv, 4), turned_uv(uv, 0));
    assert_eq!(turned_uv(uv, 7), turned_uv(uv, 3));
}

#[test]
fn a_wall_a_player_squared_off_is_laid_all_one_way() {
    // The rule that replaced the one this module was written for.
    // Turning each face by a hash breaks up a hillside, and it
    // breaks up a wall exactly as thoroughly -- so a floor of stone
    // the player laid by hand came out as a patchwork of the same
    // texture at four different angles. What the game scatters may
    // turn; what a player builds may not.
    let out = super::transparency_tests::mesh_of(&super::transparency_tests::cache_of(
        |_, y, _| if y < 4 { BLOCK_STONE } else { BLOCK_AIR },
    ));
    let laid: std::collections::HashSet<[i32; 2]> = out
        .vertices
        .iter()
        .filter(|v| v.position[1] == 4.0)
        // The floor's four corners. The rest of its edge carries a vertex
        // at every block, where it lies on the chunk's seams
        // (`seam_marks`), and each of those reads the coordinate of its own
        // place along the edge -- more coordinates, no more orientations.
        .filter(|v| [v.position[0], v.position[2]].iter().all(|c| *c == 0.0 || *c == 16.0))
        .map(|v| {
            let uv = v.uv();
            [uv[0] as i32, uv[1] as i32]
        })
        .collect();
    // Four corners, one orientation: exactly the four UVs of the
    // unit square, not eight or twelve of them.
    assert_eq!(laid.len(), 4, "a field of stone was laid every which way");
}

#[test]
fn what_has_an_up_is_left_alone_and_so_is_what_gets_built_with() {
    // A plank turned sideways or a log lying across its own grain
    // was always worse than the repetition it hid. Building blocks
    // are now on the same list, and for the same kind of reason:
    // two of them side by side have to match.
    for id in [BLOCK_LOG, BLOCK_GRASS, BLOCK_STONE, primitive_shared::types::BLOCK_DIRT] {
        for face in 0..6 {
            assert!(!texture_turns(id, face), "{id} turned on face {face}");
        }
    }
    // What is scattered rather than built still turns: you cannot
    // build a wall out of pebbles, and a hundred of them all facing
    // the same way is a lattice.
    assert!(texture_turns(primitive_shared::types::BLOCK_PEBBLE, 0));
    assert!(texture_turns(primitive_shared::types::BLOCK_FLINT, 0));
}
