use super::plant_tests::{cache_of, mesh_of};
use super::*;
use primitive_shared::types::{with_layers, BLOCK_SAND, BLOCK_SNOW, BLOCK_STONE};

/// How many quads the mesh holds. Everything the cube path emits is
/// four vertices, so this is exact.
/// How many block faces a mesh covers -- **cells, not quads.**
///
/// These tests are about which faces exist, and merging coplanar
/// faces means the two stopped being the same number: two snow
/// blocks side by side still show ten faces, but their tops are one
/// rectangle now. Counting quads would make every one of these tests
/// a statement about the merge instead of about the culling it is
/// checking. See `MERGE_COPLANAR_FACES`.
fn faces_of(mesh: &MeshBuffers) -> usize {
    assert_eq!(mesh.vertices.len() % 4, 0, "something emitted a partial quad");
    mesh.vertices
        .chunks_exact(4)
        .map(|quad| {
            let span = |axis: usize| {
                let values = quad.iter().map(|v| v.position[axis]);
                let lo = values.clone().fold(f32::MAX, f32::min);
                values.fold(f32::MIN, f32::max) - lo
            };
            // A quad covers the cells its two in-plane extents make;
            // the third extent is zero, and `max(1.0)` turns it into
            // the multiplicative identity rather than a zero that
            // would swallow the answer.
            let cells: f32 = (0..3).map(|axis| span(axis).round().max(1.0)).product();
            cells as usize
        })
        .sum()
}

/// A world holding nothing but the cells listed.
fn just(blocks: &[((i32, i32, i32), BlockId)]) -> Neighbourhood {
    cache_of(|x, y, z| {
        blocks
            .iter()
            .find(|((bx, by, bz), _)| (*bx, *by, *bz) == (x, y, z))
            .map_or(BLOCK_AIR, |(_, id)| *id)
    })
}

#[test]
fn asking_for_a_layer_gives_back_the_whole_block() {
    // The removal, stated as an equation. Every caller that used to
    // build a drift now builds a block, including the ones in old
    // saves -- which is what makes the change need no migration.
    for depth in 1..8u8 {
        assert_eq!(with_layers(BLOCK_SNOW, depth), BLOCK_SNOW, "depth {depth}");
        assert_eq!(block_height(with_layers(BLOCK_SAND, depth)), 1.0);
    }
}

#[test]
fn a_block_of_sand_is_meshed_exactly_like_a_block_of_stone() {
    // Loose material must cost nothing to anything that is not
    // loose: face for face and corner for corner.
    let sand = mesh_of(&cache_of(|_, y, _| if y == 0 { BLOCK_SAND } else { BLOCK_AIR }));
    let stone = mesh_of(&cache_of(|_, y, _| if y == 0 { BLOCK_STONE } else { BLOCK_AIR }));
    assert_eq!(sand.vertices.len(), stone.vertices.len());
    assert_eq!(sand.indices.len(), stone.indices.len());
    // ...and standing at the same height, which is what a layer
    // used to change.
    let top = |mesh: &MeshBuffers| {
        mesh.vertices
            .iter()
            .fold(f32::MIN, |hi, v| hi.max(v.position[1]))
    };
    assert_eq!(top(&sand), top(&stone));
}

#[test]
fn two_blocks_of_snow_share_no_wall() {
    // Two coplanar depth-writing quads in the same place z-fight,
    // and a snowfield made of them flickers along every seam.
    //
    // Away from the chunk's own edges: a rectangle lying along a chunk
    // seam takes a vertex at every block of it (`seam_marks`), which is
    // a triangle more and not a face more.
    let apart = faces_of(&mesh_of(&just(&[
        ((5, 1, 5), BLOCK_SNOW),
        ((7, 1, 5), BLOCK_SNOW),
    ])));
    let touching = faces_of(&mesh_of(&just(&[
        ((5, 1, 5), BLOCK_SNOW),
        ((6, 1, 5), BLOCK_SNOW),
    ])));
    assert_eq!(apart, 12, "two lone blocks should be two closed boxes");
    assert_eq!(touching, 10, "the wall between two touching blocks was drawn");
}
