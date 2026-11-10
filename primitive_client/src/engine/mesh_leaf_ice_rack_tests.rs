use super::transparency_tests::{cache_of, mesh_of};
use super::*;
use primitive_shared::types::{BLOCK_ICE, BLOCK_LEAVES, BLOCK_STONE, BLOCK_WATER};

/// The blended range as triangles of positions.
fn water_triangles(mesh: &MeshBuffers) -> Vec<[[f32; 3]; 3]> {
    mesh.indices[mesh.sprite_end as usize..]
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize].position))
        .collect()
}

/// Is the point (x, z) under one of these triangles, all of whose corners
/// are at `height`?
fn covered_at(triangles: &[[[f32; 3]; 3]], height: f32, (x, z): (f32, f32)) -> bool {
    triangles.iter().any(|t| {
        if t.iter().any(|p| (p[1] - height).abs() > 1e-4) {
            return false;
        }
        let side = |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]) * (z - a[2]) - (b[2] - a[2]) * (x - a[0]);
        let (d0, d1, d2) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
        (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
    })
}

#[test]
fn a_bush_sunk_to_the_brim_leaves_no_hole_in_the_surface_over_it() {
    // **"у листвы проблемы с рендером".** A bush three by three sunk in a
    // pond with its top at the surface. Two things opened the pond over
    // it. The surface of a cell averages its corners with the water round
    // them, and a flooded crown is leaves by its id, so the corner where
    // four cells of the bush met counted nothing: 0/0, NaN, and the GPU
    // dropped every triangle touching it. And the middle cell has leaves
    // on four sides and air over it, so it was dry and drew no surface
    // at all. From above: a hole in the water with the bush in it. From
    // under the surface: the sky through the leaves.
    let fill = |x: i32, y: i32, z: i32| match y {
        _ if (7..=9).contains(&x) && (7..=9).contains(&z) && (4..=5).contains(&y) => BLOCK_LEAVES,
        0..=3 => BLOCK_STONE,
        4..=5 => BLOCK_WATER,
        _ => BLOCK_AIR,
    };
    let mesh = mesh_of(&cache_of(fill));
    let triangles = water_triangles(&mesh);
    for t in &triangles {
        assert!(t.iter().flatten().all(|c| c.is_finite()), "a water corner the mesher could not put a height on: {t:?}");
    }
    let surface = 5.0 + primitive_shared::fluid::surface_height(BLOCK_WATER);
    for x in 6..=10 {
        for z in 6..=10 {
            assert!(
                covered_at(&triangles, surface, (x as f32 + 0.5, z as f32 + 0.5)),
                "the pond is open over ({x}, {z}), in or beside the bush"
            );
        }
    }
}

#[test]
fn the_water_in_a_flooded_crown_walls_off_a_dry_crown_beside_it() {
    // A bush five wide, sunk to its top layer, which stands out of the
    // water. Its middle is two cells from the pond on every side, which
    // is past what the mesher reads (`wet_through_the_leaves`), so it
    // stays dry -- and the water round it has to wall it off, or it is
    // a hole through the pond that the sky shows through
    // (`dry_beside_a_flooded_crown`).
    let fill = |x: i32, y: i32, z: i32| match y {
        _ if (6..=10).contains(&x) && (6..=10).contains(&z) && (4..=6).contains(&y) => BLOCK_LEAVES,
        0..=3 => BLOCK_STONE,
        4..=5 => BLOCK_WATER,
        _ => BLOCK_AIR,
    };
    let mesh = mesh_of(&cache_of(fill));
    let walls = water_triangles(&mesh)
        .into_iter()
        .filter(|t| {
            t.iter().all(|p| (p[0] - 8.0).abs() < 1e-4 && (8.0..=9.0).contains(&p[2]) && (4.8..=6.0).contains(&p[1]))
        })
        .count();
    assert!(walls > 0, "nothing closes the dry middle of the bush off from the water beside it");
}

#[test]
fn a_crown_in_the_air_is_not_filled_on_its_neighbours_word() {
    // The other side of `wet_through_the_leaves`: a crown walled in by
    // crowns is only filled when one of them has water beside it. A
    // tree's crown over dry ground has none, and must draw no water.
    let fill = |x: i32, y: i32, z: i32| match y {
        _ if (6..=10).contains(&x) && (6..=10).contains(&z) && (6..=8).contains(&y) => BLOCK_LEAVES,
        0..=3 => BLOCK_STONE,
        _ => BLOCK_AIR,
    };
    let mesh = mesh_of(&cache_of(fill));
    assert!(water_triangles(&mesh).is_empty(), "a crown in the air drew water in it");
}

#[test]
fn ice_hides_its_cell_as_stone_does() {
    // **Light passes ice; sight does not** (`hides_its_cell_from_sight`).
    // Read as a leaf, a sheet of ice drew every face between two of its
    // cells, and a leaf lying on it drew its underside in the plane of
    // the ice's top -- two depth-writing quads in one place.
    let fill = |x: i32, y: i32, z: i32| match y {
        _ if (x, y, z) == (8, 6, 8) => BLOCK_LEAVES,
        _ if (7..=9).contains(&x) && (7..=9).contains(&z) && y == 5 => BLOCK_ICE,
        0..=4 => BLOCK_STONE,
        _ => BLOCK_AIR,
    };
    let mesh = mesh_of(&cache_of(fill));
    let triangles: Vec<[[f32; 3]; 3]> = mesh
        .indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize].position))
        .collect();
    let inside = triangles
        .iter()
        .filter(|t| {
            let c = [0, 1, 2].map(|a| t.iter().map(|p| p[a]).sum::<f32>() / 3.0);
            (7.01..9.99).contains(&c[0]) && (7.01..9.99).contains(&c[2]) && (5.01..5.99).contains(&c[1])
        })
        .count();
    assert_eq!(inside, 0, "faces drawn between two cells of ice, inside the sheet");
    // Under the leaf, in the ice's top plane: one quad's two triangles.
    let on_the_shared_plane = triangles.iter().filter(|t| covered_at(&[**t], 6.0, (8.5, 8.4))).count();
    assert_eq!(on_the_shared_plane, 1, "the leaf and the ice under it both drew the plane they share");
}

#[test]
fn ice_is_lit_as_the_ground_is_and_not_as_a_canopy() {
    // Ice is in the cutout pass because light passes it, and the cube
    // path used to read "cutout" as "leaf": the ice was lit flat from the
    // cell in front and two levels were taken off for a canopy it is not
    // part of. A frozen bay was a grey sheet darker than its shore, and a
    // torch on it lit it in squares. The top of a cell of ice has to carry
    // exactly the light a cell of stone in its place would.
    // Over the whole floor, not the one cell: the stone's top is merged
    // into quads far wider than a cell, and they carry the same light
    // word as every cell under them.
    let top_light = |middle: BlockId, near: bool| {
        let mesh = mesh_of(&cache_of(move |x, y, z| match y {
            _ if (x, y, z) == (8, 4, 8) => middle,
            0..=4 => BLOCK_STONE,
            _ => BLOCK_AIR,
        }));
        let mut lights: Vec<u32> = mesh
            .vertices
            .iter()
            .filter(|v| {
                let p = v.position;
                (p[1] - 5.0).abs() < 1e-4
                    && (!near || ((8.0..=9.0).contains(&p[0]) && (8.0..=9.0).contains(&p[2])))
            })
            .map(|v| v.light())
            .collect();
        lights.sort_unstable();
        lights.dedup();
        lights
    };
    let ice = top_light(BLOCK_ICE, true);
    assert!(!ice.is_empty(), "the ice drew no top");
    assert_eq!(ice, top_light(BLOCK_STONE, false), "ice is lit differently from the stone it stands in for");
}

#[test]
fn a_model_bigger_than_its_cell_wears_its_picture_on_every_face() {
    // **"текстура сушилки 2x2 -- месиво".** The whole rack is written to
    // thirty-two sixteenths, and a side reads its picture's `v` as
    // `1 - y`: at y 2 that is -1, which the unsigned fine coordinate took
    // as nought. The upper cell of every pole wore one row of bark
    // stretched the length of it. A face is cut from its picture at one
    // texel a sixteenth, so on every face the picture has to run exactly
    // as far as the face does, along both of its sides.
    use primitive_shared::types::{rack_cells, Facing};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        let block = rack_cells((0, 0, 0), facing)[0].1;
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        rack_block([0.0; 3], block, RackColumns::Whole(0, 0), &FaceLayers::empty_for_test(), 0xFF, &mut vertices, &mut indices);
        assert!(!vertices.is_empty(), "{facing:?}: the whole rack drew nothing");
        for quad in vertices.chunks_exact(4) {
            let span = |values: [f32; 4]| {
                values.iter().cloned().fold(f32::MIN, f32::max) - values.iter().cloned().fold(f32::MAX, f32::min)
            };
            // The lengths of the quad's own edges, not its extent along
            // the world's axes: a pole is a tilted box, and a face along
            // it is longer than the height it spans.
            let edge = |a: usize, b: usize| {
                let (p, q) = (quad[a].position, quad[b].position);
                ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
            };
            let mut sides = [edge(0, 1), edge(1, 2)];
            sides.sort_by(|a, b| b.total_cmp(a));
            let mut worn = [0, 1].map(|a| span([0, 1, 2, 3].map(|k| quad[k].uv()[a])));
            worn.sort_by(|a, b| b.total_cmp(a));
            for (side, picture) in sides.iter().zip(worn) {
                assert!(
                    (side - picture).abs() < 2.0 / FINE_UNITS,
                    "{facing:?}: a face {side} blocks long wears {picture} of its picture -- {:?}",
                    quad.iter().map(|v| (v.position, v.uv())).collect::<Vec<_>>()
                );
            }
        }
    }
}

/// **Meat and fish on a rack swing on their hooks in the wind, and not under a
/// roof** ("мясо и рыба на сушилке должны качаться на ветру"). Under open sky
/// every corner of what hangs carries how far below the ridge it hangs
/// (`swing_on_hook`) -- nothing at the hook, something at the free end -- and
/// names where it reads the wind, a different place for different pieces, so
/// they do not swing as one curtain; and it still wears the place in its
/// picture it wore. Under a roof none of it moves. The frame never does.
#[test]
fn what_hangs_on_a_rack_swings_on_its_hook_in_the_open_and_hangs_still_under_a_roof() {
    use crate::engine::sway::{ANCHOR_SHIFT, SWAY_SHIFT, SWAY_STEPS};
    use primitive_shared::types::{rack_cells, Facing};
    let reach = |v: &Vertex| if v.uv & FINE_UV_BIT != 0 { 0 } else { (v.uv >> SWAY_SHIFT) & SWAY_STEPS };
    let root = |v: &Vertex| {
        let (ax, az) = ((v.uv >> ANCHOR_SHIFT) & 3, (v.uv >> (ANCHOR_SHIFT + 2)) & 3);
        (ax != 0 && az != 0).then(|| (v.position[0].floor() as i32 + ax as i32 - 2, v.position[2].floor() as i32 + az as i32 - 2))
    };
    // Raw meat on the near column, a fish on the far (`rack::HANGING`).
    for (goods, name) in [((3, 3), "meat"), ((5, 5), "fish")] {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let block = rack_cells((0, 0, 0), facing)[0].1;
            let layers = FaceLayers::empty_for_test();
            let at = [16.0, 40.0, 16.0];
            let draw = |columns: RackColumns, light: u8| {
                let (mut vertices, mut indices) = (Vec::new(), Vec::new());
                rack_block(at, block, columns, &layers, light, &mut vertices, &mut indices);
                vertices
            };
            let frame = draw(RackColumns::Whole(0, 0), 0x0F).len();
            let open = draw(RackColumns::Whole(goods.0, goods.1), 0x0F);
            let roofed = draw(RackColumns::Whole(goods.0, goods.1), 0x08);
            if open.len() == frame {
                // A fish is drawn from its own picture's outline, which the
                // empty picture table has none of.
                assert_eq!(name, "fish");
                continue;
            }
            assert!(open[..frame].iter().all(|v| reach(v) == 0), "{name} {facing:?}: the frame of a rack sways");
            let hung = &open[frame..];
            assert!(roofed[frame..].iter().all(|v| reach(v) == 0), "{name} {facing:?}: goods under a roof swing");
            let ridge_top = at[1] + 27.0 / 16.0;
            assert!(
                hung.iter().filter(|v| v.position[1] >= ridge_top - 1e-4).all(|v| reach(v) == 0),
                "{name} {facing:?}: a corner at the hook moves"
            );
            let lowest = hung.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
            assert!(
                hung.iter().filter(|v| v.position[1] <= lowest + 1e-4).all(|v| reach(v) > 0),
                "{name} {facing:?}: the free end of what hangs does not move"
            );
            assert!(hung.iter().all(|v| root(v).is_some()), "{name} {facing:?}: a corner that swings reads the wind where it stands");
            // Where each piece reads the wind, by the cell it hangs in: one
            // place a piece, and no two pieces of a column at the same one.
            let pieces = if name == "meat" { 8 } else { 6 };
            let mut roots: Vec<_> =
                hung.iter().filter_map(|v| Some(((v.position[0].floor() as i32, v.position[2].floor() as i32), root(v)?))).collect();
            roots.sort_unstable();
            roots.dedup();
            assert_eq!(roots.len(), pieces, "{name} {facing:?}: {pieces} pieces read the wind in {} places: {roots:?}", roots.len());
            // ...and wears its picture where it did, to a quarter texel.
            for (moving, still) in hung.iter().zip(&roofed[frame..]) {
                let (a, b) = (moving.uv(), still.uv());
                assert!(
                    (a[0] - b[0]).abs() <= 0.5 / 64.0 + 1e-4 && (a[1] - b[1]).abs() <= 0.5 / 64.0 + 1e-4,
                    "{name} {facing:?}: a swinging corner wears {a:?} of its picture, still {b:?}"
                );
                assert_eq!(moving.tex_layer(), still.tex_layer(), "{name} {facing:?}: a swinging piece changed its picture");
            }
        }
    }
}

/// **A chunk is drawn again for the shine when ice is in its solid range,
/// and not otherwise** (`MeshBuffers::shines`): the renderer draws no chunk
/// twice that has nothing to shine, and misses none that has.
#[test]
fn a_chunk_with_ice_in_it_is_marked_to_shine_and_one_of_stone_is_not() {
    use crate::engine::texture::FaceLayers;
    let build = |fill: &dyn Fn(i32, i32, i32) -> BlockId| {
        let layers = FaceLayers::by_kind_for_test();
        let ice = layers.layer_for_face(BLOCK_ICE, 0);
        let layers = layers.shining_for_test(&[ice]);
        let mut out = MeshBuffers::default();
        build_mesh(ChunkPos::new(0, 0), &cache_of(fill), &layers, &primitive_shared::worldgen::WorldGen::new(4321), &mut out);
        out
    };
    let pond = build(&|x, y, z| match y {
        5 if (7..=9).contains(&x) && (7..=9).contains(&z) => BLOCK_ICE,
        0..=4 => BLOCK_STONE,
        _ => BLOCK_AIR,
    });
    assert!(pond.shines, "a frozen pond's chunk is not drawn for the shine");
    let quarry = build(&|_, y, _| if y <= 4 { BLOCK_STONE } else { BLOCK_AIR });
    assert!(!quarry.shines, "a chunk of stone is drawn again for nothing");
    // ...and the flag goes with the mesh it was found in: a mesh cleared for
    // reuse by the next chunk says nothing of the last one.
    let mut reused = pond;
    reused.clear();
    assert!(!reused.shines);
}
