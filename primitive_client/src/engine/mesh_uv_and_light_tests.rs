use super::*;
use crate::engine::texture::FaceLayers;
use primitive_shared::types::BLOCK_STONE;

#[test]
fn every_vertical_face_has_the_texture_top_at_the_top() {
    // v = 0 is the top of the image. A corner at y = 1 (the top edge
    // of the block) must therefore map to v = 0 on all four sides.
    // Getting this wrong is what put the grass strip on its side.
    for face in [2usize, 3, 4, 5] {
        let top = face_uv(face, [0.0, 1.0, 0.0]);
        let bottom = face_uv(face, [0.0, 0.0, 0.0]);
        assert_eq!(top[1], 0.0, "face {face}: block top should be image top");
        assert_eq!(bottom[1], 1.0, "face {face}: block bottom should be image bottom");
    }
}

#[test]
fn side_faces_are_not_rotated() {
    // The two bottom corners of a side face must share v, and differ
    // in u. Before the fix, u followed the vertical axis on the
    // east/west faces, which rotated those textures by 90 degrees.
    for (face, a, b) in [
        (2usize, [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]), // +X: varies in z
        (3usize, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]), // -X: varies in z
        (4usize, [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]), // +Z: varies in x
        (5usize, [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]), // -Z: varies in x
    ] {
        let uv_a = face_uv(face, a);
        let uv_b = face_uv(face, b);
        assert_eq!(uv_a[1], uv_b[1], "face {face}: both corners are on the bottom edge");
        assert_ne!(uv_a[0], uv_b[0], "face {face}: u must run along the face");
    }
}

#[test]
fn each_face_covers_the_whole_texture_exactly_once() {
    // All four corners must map to the four distinct corners of the
    // image -- no duplicates (degenerate mapping), nothing outside.
    let face_defs = faces();
    for (face_index, face) in face_defs.iter().enumerate() {
        let mut seen: Vec<[i32; 2]> = face
            .corners
            .iter()
            .map(|c| {
                let uv = face_uv(face_index, *c);
                assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
                [uv[0] as i32, uv[1] as i32]
            })
            .collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 4, "face {face_index} maps corners ambiguously");
    }
}

#[test]
fn opposite_side_faces_read_the_same_way_round() {
    // Standing outside the block, the +Z and -Z faces should both
    // show the texture the right way round rather than one being a
    // mirror of the other. Their u axes therefore run opposite ways
    // in world space.
    let south_left = face_uv(4, [0.0, 0.0, 1.0])[0];
    let north_left = face_uv(5, [1.0, 0.0, 0.0])[0];
    assert_eq!(south_left, 0.0);
    assert_eq!(north_left, 0.0);
}

/// The 3x3 ring the face loop gathers, with every cell the same.
fn lit_ring(sky: u8, block: u8) -> [[u8; 3]; 3] {
    [[(sky & 0x0F) | ((block & 0x0F) << 4); 3]; 3]
}

#[test]
fn corner_light_averages_open_neighbours() {
    let ring = lit_ring(8, 4);
    let (sky, block) = corner_light(&ring, 2, 2, false, false, false);
    assert_eq!((sky, block), (8, 4), "a uniformly lit area averages to itself");
}

#[test]
fn corner_light_ignores_opaque_neighbours_instead_of_counting_them_as_dark() {
    // With one side walled off, the average must stay at the open
    // cells' level. Counting the wall as 0 would smear a shadow
    // along every wall base.
    let mut ring = lit_ring(12, 0);
    // Darken the cell we're about to call opaque, to prove it is
    // skipped rather than averaged in.
    ring[2][1] = 0;
    let (sky, _) = corner_light(&ring, 2, 2, true, false, false);
    assert_eq!(sky, 12, "opaque neighbours must not drag the average down");
}

#[test]
fn corner_light_varies_across_a_gradient() {
    // The whole point of smooth lighting: two corners of the same
    // face sitting in different light must come out different.
    let mut ring = lit_ring(0, 0);
    for (ia, row) in ring.iter_mut().enumerate() {
        for cell in row.iter_mut() {
            *cell = ia as u8 * 6;
        }
    }
    let left = corner_light(&ring, 0, 1, false, false, false);
    let right = corner_light(&ring, 2, 1, false, false, false);
    assert!(
        left.0 < right.0,
        "smooth lighting should follow the gradient ({} vs {})",
        left.0,
        right.0
    );
}

#[test]
fn the_ring_a_face_gathers_is_the_one_its_corners_read() {
    // The refactor this guards: AO and smooth light used to sample
    // the world per corner, and now read a ring gathered once per
    // face. A ring indexed the wrong way round would put each
    // corner's shading on the opposite corner -- which looks like
    // lighting, just wrong, and no other test would notice.
    //
    // A wall on one side of an otherwise open face: the two corners
    // against the wall must come out darker than the two away from
    // it.
    let cache = cache_with_wall();
    let layers = FaceLayers::empty_for_test();
    let mut out = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut out);

    // The top face of the block at (5, 5, 5): its corners at x = 6
    // touch the wall at x = 6, the ones at x = 5 do not.
    let top_face = faces()
        .iter()
        .position(|f| f.neighbor == [0, 1, 0])
        .expect("no upward face") as u32;
    let ao_of = |v: &Vertex| (v.light() >> 8) & 0x3;
    let top: Vec<&Vertex> = out
        .vertices
        .iter()
        .filter(|v| (v.light() >> 10) & 0x7 == top_face)
        .filter(|v| v.position[1] == 6.0)
        .filter(|v| v.position[0] >= 5.0 && v.position[0] <= 6.0)
        .filter(|v| v.position[2] >= 5.0 && v.position[2] <= 6.0)
        .collect();
    assert_eq!(top.len(), 4, "expected one quad on top of the block");
    let against_wall: Vec<u32> = top
        .iter()
        .filter(|v| v.position[0] == 6.0)
        .map(|v| ao_of(v))
        .collect();
    let away: Vec<u32> = top
        .iter()
        .filter(|v| v.position[0] == 5.0)
        .map(|v| ao_of(v))
        .collect();
    assert_eq!(against_wall.len(), 2);
    assert_eq!(away.len(), 2);
    assert!(
        against_wall.iter().max() < away.iter().min(),
        "the corners beside the wall are not the darkened ones: {against_wall:?} vs {away:?}"
    );
}

/// One block to mesh, with a wall of stone one cell to its +x side.
fn cache_with_wall() -> Neighbourhood {
    let mut cache = Neighbourhood::default();
    for cell in cache.light.iter_mut() {
        *cell = 0x0F;
    }
    cache.blocks[padded_index(5 + PAD as usize, 5, 5 + PAD as usize)] = BLOCK_STONE;
    for y in 5..8 {
        cache.blocks[padded_index(6 + PAD as usize, y, 5 + PAD as usize)] = BLOCK_STONE;
    }
    cache.recompute_ceiling();
    cache
}
