use super::*;
use crate::engine::texture::FaceLayers;
use primitive_shared::types::{BLOCK_DIRT, BLOCK_LEAVES, BLOCK_TALL_GRASS};
use primitive_shared::worldgen::WorldGen;

fn mesh_of(fill: impl Fn(i32, i32, i32) -> BlockId) -> MeshBuffers {
    let mut cache = Neighbourhood::default();
    for pz in 0..PADDED_Z {
        for px in 0..PADDED_X {
            for y in 0..CHUNK_SIZE_Y {
                cache.blocks[padded_index(px, y, pz)] =
                    fill(px as i32 - PAD, y as i32, pz as i32 - PAD);
                cache.light[padded_index(px, y, pz)] = 0x0F;
            }
        }
    }
    cache.recompute_ceiling();
    let mut out = MeshBuffers::default();
    build_mesh(
        ChunkPos::new(0, 0),
        &cache,
        &FaceLayers::empty_for_test(),
        &WorldGen::new(1),
        &mut out,
    );
    out
}

#[test]
fn a_rack_of_four_cells_is_drawn_once_and_not_as_four_racks() {
    // The near bottom draws the whole frame; the other three cells used
    // to draw a one-cell frame each on top of it (`RackColumns`).
    use primitive_shared::types::{rack_cells, Facing};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let cells = rack_cells((6, 1, 6), facing);
        // In the air, with no floor: a model standing on a floor stops
        // the floor's faces merging round it, which is geometry that is
        // not the rack's and would muddy the count.
        let whole = mesh_of(|x, y, z| cells.iter().find(|(at, _)| *at == (x, y, z)).map_or(BLOCK_AIR, |&(_, id)| id));
        let (mut v, mut i) = (Vec::new(), Vec::new());
        rack_block([0.0; 3], cells[0].1, RackColumns::Whole(0, 0), &FaceLayers::empty_for_test(), 0xFF, &mut v, &mut i);
        assert_eq!(
            whole.vertices.len(),
            v.len(),
            "{facing:?}: four cells of one rack drew more than the one frame -- the other three are drawing racks of their own"
        );
    }
}

/// The goods hung on a whole rack of this facing, alone: what
/// `rack_block` draws past the bare frame.
fn hung_goods_of(facing: primitive_shared::types::Facing, near: u8, far: u8) -> Vec<Vertex> {
    use primitive_shared::types::rack_cells;
    let block = rack_cells((0, 0, 0), facing)[0].1;
    let layers = FaceLayers::empty_for_test();
    let (mut bare, mut i) = (Vec::new(), Vec::new());
    rack_block([0.0; 3], block, RackColumns::Whole(0, 0), &layers, 0xFF, &mut bare, &mut i);
    let (mut v, mut i) = (Vec::new(), Vec::new());
    rack_block([0.0; 3], block, RackColumns::Whole(near, far), &layers, 0xFF, &mut v, &mut i);
    v.split_off(bare.len())
}

#[test]
fn every_face_of_a_hung_good_carries_the_direction_its_winding_points() {
    // **A rack hangs a fish or a strip of meat, not a flat board.** The
    // slab under the ridge became strips, sods, hides and fish, and a fish
    // is its picture's silhouette stood on end, turned by whatever slant
    // the picture was drawn at, and mirrored into a solid
    // (`push_hung_silhouette`). A mirror turns a quad inside out: miss
    // the reversal and the pipeline culls the half of every fish facing
    // the player and draws the half behind it -- the rack's own
    // inside-out bug (`every_face_of_a_model_box_is_wound_to_face_outward`)
    // over again, one fish at a time. So: every quad's light word names
    // the axis nearest its winding, and every face of a silhouette across
    // the plane it hangs in points away from that plane. (A draped sheet
    // has faces turned in toward the ridge, rightly: only the
    // silhouettes are one solid either side of a plane.)
    use primitive_shared::types::{self as t, rack_far_step, Facing};
    let silhouette = |goods: u8| {
        primitive_shared::rack::HANGING[goods as usize].is_some_and(|item| {
            ![t::BLOCK_HIDE, t::BLOCK_LEATHER, t::BLOCK_RAW_MEAT, t::BLOCK_DRIED_MEAT, t::BLOCK_SALTED_MEAT, t::BLOCK_DRIED_SALTED_MEAT, t::BLOCK_SMOKED_MEAT, t::BLOCK_PEAT, t::BLOCK_DRIED_PEAT, t::BLOCK_HAY]
                .contains(&item)
        })
    };
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let (dx, dz) = rack_far_step(facing);
        // Across the ridge, in the world.
        let across = glam::Vec3::new(-dz as f32, 0.0, dx as f32);
        for goods in 1..primitive_shared::rack::HANGING.len() as u8 {
            let v = hung_goods_of(facing, goods, goods);
            assert!(!v.is_empty(), "{facing:?}: row {goods} hangs nothing");
            // The plane the goods hang in: the middle of all of them
            // across the ridge.
            let middle = v.iter().map(|p| glam::Vec3::from_array(p.position).dot(across)).sum::<f32>() / v.len() as f32;
            for quad in v.chunks_exact(4) {
                let p = |k: usize| glam::Vec3::from_array(quad[k].position);
                let wound = (p(1) - p(0)).cross(p(2) - p(1)).normalize();
                let face = ((quad[0].light() >> 10) & 7) as u8;
                assert_eq!(
                    face,
                    crate::engine::item_model::nearest_face(wound),
                    "{facing:?} row {goods}: a face wound toward {wound:?} carries face index {face}"
                );
                let centre = (p(0) + p(1) + p(2) + p(3)) * 0.25;
                let side = centre.dot(across) - middle;
                if silhouette(goods) && wound.dot(across).abs() > 0.99 && side.abs() > 0.01 {
                    assert!(
                        wound.dot(across) * side > 0.0,
                        "{facing:?} row {goods}: a face {side} off the plane the goods hang in points back into them"
                    );
                }
            }
        }
    }
}

#[test]
fn hung_goods_stay_in_their_own_column_between_the_poles_and_off_the_ground() {
    // Each column is hung between the poles crossing at its end (x 1.2 to
    // 4.4 and 27.6 to 30.8 of `misc/drying_rack_2x2.bbmodel`) and the
    // joint of the ridge at 16. The slab this replaced ran twelve
    // sixteenths from x 2 and 18 and so stood inside both far poles; a
    // fish long enough to reach the grass would stand in it.
    use primitive_shared::types::Facing;
    for goods in 1..primitive_shared::rack::HANGING.len() as u8 {
        for (near, far, span) in [(goods, 0, 4.4..16.0), (0, goods, 16.0..27.6)] {
            for vertex in hung_goods_of(Facing::North, near, far) {
                let [x, y, _] = vertex.position.map(|c| c * 16.0);
                assert!(span.contains(&x), "row {goods}: hung at x {x}, outside its column {span:?}");
                // The fold thrown over the ridge and the cord's loop round
                // it lie a texel over the ridge's top, which is 27.
                assert!((4.0..28.1).contains(&y), "row {goods}: hung at y {y}, on the ground or over the ridge");
            }
        }
    }
}

#[test]
fn a_leaf_and_a_tuft_end_up_in_different_ranges() {
    // The renderer treats them differently at distance -- filling a
    // leaf's holes is invisible, filling a tuft's would put a green
    // square in the air -- and it can only do that if the mesher
    // has told them apart.
    let out = mesh_of(|_, y, _| match y {
        0 => BLOCK_DIRT,
        1 => BLOCK_TALL_GRASS,
        4 => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    });
    assert!(out.solid_index_count > 0, "no solid ground");
    assert!(out.leaf_end > out.solid_index_count, "the leaves went missing");
    assert!(out.sprite_end > out.leaf_end, "the grass went missing");
}

#[test]
fn the_four_ranges_stay_ordered_and_cover_every_index() {
    // The renderer draws four slices back to back. If they ever
    // stopped being ordered and contiguous, triangles would be drawn
    // twice or not at all.
    let out = mesh_of(|_, y, _| match y {
        0 => BLOCK_DIRT,
        1 => BLOCK_TALL_GRASS,
        4 => BLOCK_LEAVES,
        6 => primitive_shared::types::BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    assert!(out.solid_index_count <= out.leaf_end);
    assert!(out.leaf_end <= out.sprite_end);
    assert!(out.sprite_end as usize <= out.indices.len());
    assert!(
        (out.indices.len() as u32) > out.sprite_end,
        "the water went missing"
    );
    let vertices = out.vertices.len() as u32;
    assert!(out.indices.iter().all(|i| *i < vertices));
}

#[test]
fn a_chunk_of_bare_stone_pays_for_none_of_the_other_three() {
    let out = mesh_of(|_, y, _| if y < 3 { primitive_shared::types::BLOCK_STONE } else { BLOCK_AIR });
    assert!(out.solid_index_count > 0);
    assert_eq!(out.solid_index_count, out.leaf_end);
    assert_eq!(out.leaf_end, out.sprite_end);
    assert_eq!(out.sprite_end as usize, out.indices.len());
}
