use super::*;
use crate::engine::texture::FaceLayers;
use primitive_shared::types::{
    BLOCK_DIRT, BLOCK_LEAVES, BLOCK_STONE, BLOCK_TALL_GRASS,
};
use primitive_shared::worldgen::WorldGen;

pub(super) fn cache_of(fill: impl Fn(i32, i32, i32) -> BlockId) -> Neighbourhood {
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
    cache
}

pub(super) fn mesh_of(cache: &Neighbourhood) -> MeshBuffers {
    let mut out = MeshBuffers::default();
    build_mesh(
        ChunkPos::new(0, 0),
        cache,
        &FaceLayers::empty_for_test(),
        &WorldGen::new(4321),
        &mut out,
    );
    out
}

/// One tuft standing on dirt in the corner of an otherwise empty
/// chunk.
fn one_tuft() -> Neighbourhood {
    cache_of(|x, y, z| match (x, y, z) {
        (0, 0, 0) => BLOCK_DIRT,
        (0, 1, 0) => BLOCK_TALL_GRASS,
        _ => BLOCK_AIR,
    })
}

#[test]
fn a_meadow_is_meshed_thicker_at_every_grass_step_and_only_on_open_turf() {
    use crate::engine::meadow::Density;
    // A lawn of turf, with a slab of stone over one corner of it and a
    // bare patch of sand in another.
    let lawn = || {
        cache_of(|x, y, z| match (x, y, z) {
            (_, 0, _) if x >= 12 && z >= 12 => primitive_shared::types::BLOCK_SAND,
            (_, 0, _) => primitive_shared::types::BLOCK_GRASS,
            (_, 1, _) if x < 4 && z < 4 => primitive_shared::types::BLOCK_STONE,
            _ => BLOCK_AIR,
        })
    };
    let sprites = |density: Density| {
        let mut cache = lawn();
        cache.grow_blades(density);
        let out = mesh_of(&cache);
        (out.sprite_end - out.leaf_end, out)
    };
    let counts: Vec<u32> = Density::ALL.iter().map(|&d| sprites(d).0).collect();
    assert_eq!(counts[0], 0, "OFF laid blades");
    assert!(counts.windows(2).all(|w| w[1] > w[0]), "a step was no thicker than the one below it: {counts:?}");
    // Every blade is rooted on open turf: not under the stone, not on
    // the sand, and on the turf's top.
    let (_, out) = sprites(Density::Lush);
    for &index in &out.indices[out.leaf_end as usize..out.sprite_end as usize] {
        let v = out.vertices[index as usize];
        let (x, z) = (v.position[0], v.position[2]);
        assert!(!(x < 4.0 && z < 4.0), "a blade under the stone at {:?}", v.position);
        assert!(!(x > 12.0 && z > 12.0), "a blade on the sand at {:?}", v.position);
        assert!(v.position[1] >= 1.0 - 1e-4, "a blade below the turf's top at {:?}", v.position);
    }
    // ...and a snapshot nobody told draws none: what every other test
    // and photograph of a mesh was taken with.
    assert_eq!(mesh_of(&lawn()).sprite_end, mesh_of(&lawn()).leaf_end);
}

#[test]
fn no_blade_grows_in_a_cell_something_stands_in_or_on_mown_turf_and_fewer_beside_a_bush() {
    // "Трава растёт внутри других растений": a flower in every fourth
    // cell of one row, a mown strip across the lawn, and a berry bush
    // with the lawn round it. The meadow's blades (the sprites carrying
    // the cover bit) stay out of the flowers' cells and off the strip.
    use crate::engine::meadow::Density;
    use primitive_shared::types::{BLOCK_BERRY_BUSH, BLOCK_FLOWER, BLOCK_GRASS};
    let mown = primitive_shared::garden::mown(BLOCK_GRASS).unwrap();
    let flower_at = |x: i32, z: i32| z == 2 && x % 4 == 1;
    let lawn = |bush: bool| {
        cache_of(move |x, y, z| match (x, y, z) {
            (_, 0, 6) => mown,
            (_, 0, _) => BLOCK_GRASS,
            (x, 1, z) if flower_at(x, z) => BLOCK_FLOWER,
            (10, 1, 12) if bush => BLOCK_BERRY_BUSH,
            _ => BLOCK_AIR,
        })
    };
    let blades = |bush: bool| {
        let mut cache = lawn(bush);
        cache.grow_blades(Density::Lush);
        let out = mesh_of(&cache);
        out.indices[out.leaf_end as usize..out.sprite_end as usize]
            .iter()
            .map(|&i| out.vertices[i as usize])
            // A blade is a whole-picture sprite; a flower's head is boxes
            // on the fine coordinate (`plant_model`), whose bits can
            // happen to read as the cover bit.
            .filter(|v| v.uv & crate::engine::sway::COVER_BIT != 0 && v.uv & FINE_UV_BIT == 0)
            .collect::<Vec<Vertex>>()
    };
    let all = blades(false);
    assert!(!all.is_empty(), "the lawn grew no blades at all");
    for v in &all {
        let (cx, cz) = (v.position[0].floor() as i32, v.position[2].floor() as i32);
        // A blade's corner may sit exactly on the far wall of its cell.
        let inside = |c: i32, p: f32| p > c as f32 + 1e-3 && p < c as f32 + 1.0 - 1e-3;
        assert!(
            !(flower_at(cx, cz) && inside(cx, v.position[0]) && inside(cz, v.position[2])),
            "a blade grows inside the flower at ({cx}, {cz}): {:?}",
            v.position
        );
        assert!(!(inside(6, v.position[2]) && cz == 6), "a blade grows on the mown strip: {:?}", v.position);
    }
    // Round the bush: its own cell bare, its four neighbours thinner.
    let near = |vs: &[Vertex]| {
        vs.iter()
            .filter(|v| {
                let (x, z) = (v.position[0], v.position[2]);
                (9.0..12.0).contains(&x) && (11.0..14.0).contains(&z)
            })
            .count()
    };
    let with_bush = blades(true);
    assert!(
        near(&with_bush) * 10 < near(&all) * 7,
        "the lawn round a bush was not thinner: {} blades against {}",
        near(&with_bush),
        near(&all)
    );
}

#[test]
fn a_tuft_bends_from_its_tip_and_never_from_its_root() {
    // The mesher's half of "the wind does not move the base of a stem"
    // (`sway::the_root_of_a_stem_never_moves_in_any_wind` is the
    // shader's): a tuft's corners on the ground carry no reach.
    let out = mesh_of(&one_tuft());
    let reach = |v: &Vertex| (v.uv >> crate::engine::sway::SWAY_SHIFT) & crate::engine::sway::SWAY_STEPS;
    let plant: Vec<&Vertex> = out.indices[out.leaf_end as usize..out.sprite_end as usize]
        .iter()
        .map(|&i| &out.vertices[i as usize])
        .collect();
    assert!(!plant.is_empty());
    for v in plant {
        if v.position[1] <= 1.0 + 1e-4 {
            assert_eq!(reach(v), 0, "a tuft's root carries a reach: {:?}", v.position);
        } else {
            assert!(reach(v) > 0, "a tuft's tip carries none: {:?}", v.position);
        }
    }
    // ...and the dirt it stands on carries none anywhere.
    for &i in &out.indices[..out.solid_index_count as usize] {
        assert_eq!(reach(&out.vertices[i as usize]), 0, "the ground under a tuft would sway");
    }
}

#[test]
fn a_tuft_has_one_winding_per_distinct_plane() {
    // The bug this guards: the cutout pass runs with culling off, so
    // emitting both windings put two coplanar depth-writing quads in
    // the same place. They z-fought -- the shimmer on a field seen
    // from a few blocks away -- and doubled the geometry of the
    // densest thing in the world.
    // The origin has a pair of crossed tufts; its neighbour has one.
    for (x, count) in [(0, 4), (1, 2)] {
        let out = mesh_of(&cache_of(|i, y, z| match (i - x, y, z) {
            (0, 0, 0) => BLOCK_DIRT,
            (0, 1, 0) => BLOCK_TALL_GRASS,
            _ => BLOCK_AIR,
        }));
        let sprites = &out.indices[out.solid_index_count as usize..out.sprite_end as usize];
        assert_eq!(sprites.len(), count * 6);
        let mut planes = std::collections::BTreeSet::new();
        for quad in sprites.chunks_exact(6) {
            let corners: std::collections::BTreeSet<_> = quad.iter()
                .map(|&i| out.vertices[i as usize].position.map(f32::to_bits)).collect();
            assert_eq!(corners.len(), 4);
            assert!(planes.insert(corners), "duplicate winding in tuft at {x}");
        }
    }
}

#[test]
fn a_tuft_stays_inside_its_own_cell() {
    // It is nudged off centre so a field is not a lattice. The
    // nudge is bounded by the inset, or a shifted tuft would poke
    // through the block beside it.
    let out = mesh_of(&one_tuft());
    // The plant's own vertices, found through the cutout range
    // rather than by height: the dirt cube's top corners sit at
    // exactly y = 1 too.
    let plant: std::collections::BTreeSet<u32> = out.indices
        [out.solid_index_count as usize..out.sprite_end as usize]
        .iter()
        .copied()
        .collect();
    assert_eq!(plant.len(), 16, "the paired tuft is four distinct quads");
    for vertex in plant.iter().map(|&i| &out.vertices[i as usize]) {
        let [x, y, z] = vertex.position;
        assert!((0.0..=1.0).contains(&x), "x = {x} left the cell");
        assert!((0.0..=1.0).contains(&z), "z = {z} left the cell");
        assert!((1.0..=2.1).contains(&y), "y = {y} left the cell");
    }
}

#[test]
fn the_same_cell_is_nudged_the_same_way_every_time() {
    // A plant that jumped whenever its chunk was remeshed -- which
    // is every time a block near it changes -- would be worse than
    // the grid this replaces.
    let first = mesh_of(&one_tuft());
    let second = mesh_of(&one_tuft());
    let positions = |m: &MeshBuffers| {
        m.vertices.iter().map(|v| v.position).collect::<Vec<_>>()
    };
    assert_eq!(positions(&first), positions(&second));
}

#[test]
fn neighbouring_tufts_do_not_all_stand_in_the_same_place() {
    let out = mesh_of(&cache_of(|x, y, z| match y {
        0 => BLOCK_DIRT,
        1 if (0..4).contains(&x) && (0..4).contains(&z) => BLOCK_TALL_GRASS,
        _ => BLOCK_AIR,
    }));
    // Each plant's first vertex, relative to its own cell. If the
    // jitter were not there they would all be identical.
    let offsets: Vec<i32> = out
        .vertices
        .iter()
        .filter(|v| v.position[1] > 1.0 && v.position[1] < 2.0)
        .map(|v| (v.position[0].fract() * 1000.0) as i32)
        .collect();
    let distinct: std::collections::HashSet<i32> = offsets.iter().copied().collect();
    assert!(
        distinct.len() > 4,
        "sixteen tufts stand on {} distinct offsets -- the field is a lattice",
        distinct.len()
    );
}

#[test]
fn a_loose_stone_costs_its_relief_and_a_coating_one_quad() {
    // This is the one piece of decoration in every biome, so its cost
    // is multiplied by the whole world. It was one quad for as long as
    // stones were stickers; it is the relief now ("сделай палки камни
    // и прочее 3д моделями"), and exactly the relief -- no second copy
    // of the flat quad under it, nothing per neighbour. The number
    // itself is bounded where it is made (`relief::tests::
    // what_the_things_on_the_ground_cost`). A coating is still the
    // quad: it has no thickness to give.
    //
    // **A pebble is neither**: it is stones of its own (`pebble_block`),
    // boxes with no picture to cut out, so it is drawn in the solid pass and
    // costs exactly its stones there -- and nothing in the cut-out.
    use primitive_shared::types::{BLOCK_ASH, BLOCK_DIRT, BLOCK_FLINT, BLOCK_PEBBLE};
    let mesh_with = |block| {
        mesh_of(&cache_of(|x, y, z| match (x, y, z) {
            (0, 0, 0) => BLOCK_DIRT,
            (0, 1, 0) => block,
            _ => BLOCK_AIR,
        }))
    };
    let sprites = |block| {
        let out = mesh_with(block);
        (out.sprite_end - out.leaf_end) as usize
    };
    let layers = FaceLayers::empty_for_test();
    let relief = layers.relief(BLOCK_FLINT).expect("a flint has a thickness");
    assert_eq!(sprites(BLOCK_FLINT), relief.triangles() * 3, "a stone is drawn as more than its relief");
    assert_eq!(sprites(BLOCK_ASH), 6, "a coating should be one quad");
    let (mut stones, mut stone_indices) = (Vec::new(), Vec::new());
    pebble_block([0.0; 3], 0, true, BLOCK_PEBBLE, &layers, 0x0F, &mut stones, &mut stone_indices);
    let alone = mesh_with(BLOCK_AIR).solid_index_count;
    let pebble = mesh_with(BLOCK_PEBBLE);
    assert_eq!(pebble.sprite_end - pebble.leaf_end, 0, "a pebble is drawn in the cut-out");
    assert_eq!(pebble.solid_index_count - alone, stone_indices.len() as u32, "a pebble is drawn as more than its stones");
}

#[test]
fn a_chunk_told_its_leaves_are_solid_keeps_only_the_outside_of_its_crowns_and_says_so() {
    // **The see-through canopy setting, at the mesher.** Past the line
    // (`lod::leaves_see_through_at`) a crown is drawn in the opaque pass,
    // and an opaque crown shows nothing of its inside: every face
    // between two of its own leaf cells is a triangle nobody sees, and
    // in a wood that is half the canopy. So the chunk is built as a
    // shell, and the mesh carries the flag the renderer draws by -- a
    // shell that was cut out would show sky through a hollow tree.
    //
    // And the other end of the setting must change nothing: a chunk
    // told its leaves are see-through is byte for byte the chunk
    // nobody told, which is what the game meshed before there was a
    // setting.
    let inside = |v: i32, lo: i32, hi: i32| (lo..hi).contains(&v);
    let crown = |x: i32, y: i32, z: i32| {
        if inside(x, 2, 6) && inside(y, 10, 14) && inside(z, 2, 6) {
            BLOCK_LEAVES
        } else {
            BLOCK_AIR
        }
    };
    let untold = mesh_of(&cache_of(crown));
    let mut cache = cache_of(crown);
    cache.draw_leaves_solid(false);
    let see_through = mesh_of(&cache);
    assert!(!see_through.leaves_solid, "a see-through canopy said it was solid");
    assert_eq!(see_through.indices, untold.indices, "see-through everywhere changed the mesh");
    assert_eq!(see_through.leaf_end, untold.leaf_end);
    assert_eq!(
        bytemuck::cast_slice::<Vertex, u8>(&see_through.vertices),
        bytemuck::cast_slice::<Vertex, u8>(&untold.vertices),
    );
    cache.draw_leaves_solid(true);
    let solid = mesh_of(&cache);
    assert!(solid.leaves_solid, "a shell of a canopy did not say so, and would be cut out");

    // A leaf quad is on the crown's outside when all four corners lie
    // on one of its six walls.
    let on_wall = |mesh: &MeshBuffers, quad: &[u32]| {
        let corners: Vec<[f32; 3]> = quad.iter().map(|&i| mesh.vertices[i as usize].position).collect();
        (0..3).any(|axis| {
            let (lo, hi) = if axis == 1 { (10.0, 14.0) } else { (2.0, 6.0) };
            [lo, hi].iter().any(|wall: &f32| corners.iter().all(|c| (c[axis] - wall).abs() < 0.01))
        })
    };
    let leaf_quads = |mesh: &MeshBuffers| {
        mesh.indices[mesh.solid_index_count as usize..mesh.leaf_end as usize].chunks(6).map(|q| q.to_vec()).collect::<Vec<_>>()
    };
    assert!(
        leaf_quads(&see_through).iter().any(|q| !on_wall(&see_through, q)),
        "the see-through crown has no inside to lose, so this test proves nothing"
    );
    let shell = leaf_quads(&solid);
    assert!(!shell.is_empty(), "the solid crown lost its outside too");
    for quad in &shell {
        assert!(on_wall(&solid, quad), "a solid crown still draws a face inside itself");
    }
    // ...and every wall is still there, all six of them.
    for (axis, wall) in [(0, 2.0), (0, 6.0), (1, 10.0), (1, 14.0), (2, 2.0), (2, 6.0)] {
        assert!(
            shell.iter().any(|q| q.iter().all(|&i| (solid.vertices[i as usize].position[axis] - wall).abs() < 0.01)),
            "the solid crown lost its wall at {axis} = {wall}"
        );
    }
}

#[test]
fn a_hollow_crown_is_still_cut_out_and_keeps_every_face_toward_the_air() {
    // **Past `lod::CROWN_INSIDES_CHUNKS` a see-through crown loses its
    // inside and nothing else.** The faces between two of its own leaf
    // cells go -- 42% of a canopy's triangles, and ULTRA drew them to the
    // edge of the world through a pass that pays per triangle -- while
    // the leaves stay in the cut-out range (a crown that said it was
    // solid would lose its holes and its ragged silhouette) and every
    // face that looks at air is still there, all of its area: a missing
    // one is a hole in the canopy with the sky behind it.
    let inside = |v: i32, lo: i32, hi: i32| (lo..hi).contains(&v);
    let crown = |x: i32, y: i32, z: i32| {
        if inside(x, 2, 6) && inside(y, 10, 14) && inside(z, 2, 6) {
            BLOCK_LEAVES
        } else {
            BLOCK_AIR
        }
    };
    let full = mesh_of(&cache_of(crown));
    let mut cache = cache_of(crown);
    cache.hollow_crowns(true);
    let hollow = mesh_of(&cache);
    assert!(!hollow.leaves_solid, "a hollow crown said it was solid, and would lose its holes");

    let leaf_quads = |mesh: &MeshBuffers| {
        mesh.indices[mesh.solid_index_count as usize..mesh.leaf_end as usize].chunks(6).map(|q| q.to_vec()).collect::<Vec<_>>()
    };
    // The area a mesh's leaf quads cover on one wall of the crown, in
    // square blocks: four by four, whole, or the canopy has a hole.
    let area_on = |mesh: &MeshBuffers, axis: usize, wall: f32| -> f32 {
        leaf_quads(mesh)
            .iter()
            .filter(|q| q.iter().all(|&i| (mesh.vertices[i as usize].position[axis] - wall).abs() < 0.01))
            .map(|q| {
                let corners: Vec<[f32; 3]> = q.iter().map(|&i| mesh.vertices[i as usize].position).collect();
                let span = |a: usize| {
                    let (lo, hi) = corners.iter().fold((f32::MAX, f32::MIN), |(lo, hi), c| (lo.min(c[a]), hi.max(c[a])));
                    hi - lo
                };
                let (u, v) = match axis {
                    0 => (1, 2),
                    1 => (0, 2),
                    _ => (0, 1),
                };
                span(u) * span(v)
            })
            .sum()
    };
    for (axis, wall) in [(0, 2.0), (0, 6.0), (1, 10.0), (1, 14.0), (2, 2.0), (2, 6.0)] {
        assert!(
            (area_on(&hollow, axis, wall) - 16.0).abs() < 0.01,
            "the hollow crown's wall at {axis} = {wall} covers {} of 16 square blocks",
            area_on(&hollow, axis, wall)
        );
    }
    let on_wall = |mesh: &MeshBuffers, quad: &[u32]| {
        (0..3).any(|axis| {
            let (lo, hi) = if axis == 1 { (10.0, 14.0) } else { (2.0, 6.0) };
            [lo, hi].iter().any(|wall: &f32| quad.iter().all(|&i| (mesh.vertices[i as usize].position[axis] - wall).abs() < 0.01))
        })
    };
    assert!(
        leaf_quads(&full).iter().any(|q| !on_wall(&full, q)),
        "the crown nobody told has no inside to lose, so this test proves nothing"
    );
    for quad in leaf_quads(&hollow) {
        assert!(on_wall(&hollow, &quad), "a hollow crown still draws a face inside itself");
    }
    assert!(
        hollow.leaf_end - hollow.solid_index_count < full.leaf_end - full.solid_index_count,
        "losing the inside cost no triangles"
    );
}

#[test]
fn a_chunk_told_its_stones_lie_flat_draws_each_as_one_quad() {
    // Past `lod::RELIEF_CHUNKS` the thickness is under a pixel and the
    // memory is not: a world given it everywhere held 132 MB more. So the
    // far chunk -- and any chunk `lod::coarsen` rewrote -- is the flat
    // quad again, one per stone.
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_PEBBLE};
    let mut cache = cache_of(|x, y, z| match (x, y, z) {
        (0, 0, 0) => BLOCK_DIRT,
        (0, 1, 0) => BLOCK_PEBBLE,
        _ => BLOCK_AIR,
    });
    cache.lay_stones(crate::engine::lod::StoneDetail::Flat);
    let out = mesh_of(&cache);
    assert_eq!(out.sprite_end - out.leaf_end, 6, "a far stone kept its thickness");
    cache.lay_stones(crate::engine::lod::StoneDetail::Full);
    cache.mark_coarse();
    let out = mesh_of(&cache);
    assert_eq!(out.sprite_end - out.leaf_end, 6, "a coarse chunk's stone kept its thickness");
}

#[test]
fn a_stone_stands_on_the_ground_and_no_face_of_it_lies_in_the_grass() {
    // **Standing on the ground, not in it and not over it**: its sides
    // start at the floor of the cell, or it hovers with daylight under
    // its edge, or sinks and loses its rim.
    //
    // **And nothing of it lies in the ground's own plane**, which is the
    // flicker the flat quad was lifted a fiftieth for: two coplanar faces
    // twenty blocks off land on one depth value and trade places as the
    // camera moves. The lowest upward face of a stone is its rim's top,
    // a texel up -- more than twice that fiftieth. A flint, since a pebble
    // is stones of its own (`mesh_stone_tests` asks the same of them).
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_FLINT};
    let out = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
        (0, 0, 0) => BLOCK_DIRT,
        (0, 1, 0) => BLOCK_FLINT,
        _ => BLOCK_AIR,
    }));
    let stone: Vec<&Vertex> = out.indices[out.leaf_end as usize..out.sprite_end as usize]
        .iter()
        .map(|&i| &out.vertices[i as usize])
        .collect();
    let lowest = stone.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
    let highest = stone.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max);
    assert_eq!(lowest, 1.0, "the stone does not stand on the ground");
    // Two texels of a picture laid 0.74 of a block across: a lump the
    // height of a hand, not a brick.
    assert!(highest > 1.05 && highest < 1.1, "the stone is {} tall", highest - 1.0);
    for vertex in &stone {
        assert!((0.0..=1.0).contains(&vertex.position[0]));
        assert!((0.0..=1.0).contains(&vertex.position[2]));
    }
    for quad in out.indices[out.leaf_end as usize..out.sprite_end as usize].chunks_exact(6) {
        let heights = quad.iter().map(|&i| out.vertices[i as usize].position[1]);
        let (low, high) = heights.clone().fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(y), h.max(y)));
        if low == high {
            assert!(low >= 1.02, "a face of the stone lies in the grass, at {low}");
        }
    }
}

#[test]
fn stones_do_not_all_face_the_same_way() {
    // Turned a quarter at a time by a hash of where they lie, so a
    // scattering does not read as one stone stamped over and over. A
    // flint's relief here; a pebble's stones in `mesh_stone_tests`.
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_FLINT};
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0 => BLOCK_DIRT,
        1 => BLOCK_FLINT,
        _ => BLOCK_AIR,
    }));
    // The first quad of each stone is the rim's top, the whole picture:
    // where in its cell the picture's corner went says which way round
    // the stone was laid. The stone is turned, not its picture on it --
    // turning only the picture would leave the sides where they were.
    let per_stone = FaceLayers::empty_for_test().relief(BLOCK_FLINT).expect("a flint has a thickness").drawn.len() * 6;
    let corners: std::collections::HashSet<[i32; 2]> = out.indices
        [out.leaf_end as usize..out.sprite_end as usize]
        .chunks(per_stone)
        .map(|stone| {
            let p = out.vertices[stone[0] as usize].position;
            [(p[0].rem_euclid(1.0) * 4.0) as i32, (p[2].rem_euclid(1.0) * 4.0) as i32]
        })
        .collect();
    assert!(corners.len() > 1, "every stone was laid the same way round");
}

#[test]
fn only_living_things_carry_a_tint() {
    let out = mesh_of(&cache_of(|_, y, _| match y {
        0 => BLOCK_STONE,
        1 => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    }));
    let tinted = out.vertices.iter().filter(|v| v.tint() != 0).count();
    let plain = out.vertices.iter().filter(|v| v.tint() == 0).count();
    assert!(tinted > 0, "the leaves were left the colour of the texture");
    assert!(plain > 0, "the stone was tinted as if it were alive");
    // Every tinted vertex must be one of the leaves, which start
    // above y = 1.
    for vertex in out.vertices.iter().filter(|v| v.tint() != 0) {
        assert!(vertex.position[1] >= 1.0, "something below the canopy was tinted");
    }
}

#[test]
fn every_face_of_a_grass_block_carries_the_climate() {
    // Including the sides. They used to be left alone, because their
    // texture is turf over dirt in one image and tinting all of it
    // turned the exposed earth savanna-yellow -- but a top that
    // changed colour while its own sides did not was worse. The
    // shader tints by how green each texel is instead, so the rule
    // here is simply "everything alive".
    use primitive_shared::types::BLOCK_GRASS;
    let out = mesh_of(&cache_of(|_, y, _| if y == 0 { BLOCK_GRASS } else { BLOCK_AIR }));
    assert!(!out.vertices.is_empty());
    for vertex in &out.vertices {
        assert_ne!(
            vertex.tint(),
            0,
            "a face of a grass block was left without a climate"
        );
    }
}

#[test]
fn the_tint_follows_the_climate_rather_than_being_one_colour() {
    // Two columns far enough apart to be in different weather must
    // not come out the same, or the whole thing is an expensive way
    // to multiply by a constant.
    let world = WorldGen::new(99);
    let tint_at = |gx: i32, gz: i32| {
        let (t, h) = world.climate_column(gx, gz);
        pack_tint(cooled_by_altitude(t, 30, 1.0), h)
    };
    let samples: std::collections::HashSet<u32> = (-20..20)
        .map(|step| tint_at(step * 400, step * 260))
        .collect();
    assert!(
        samples.len() > 3,
        "forty far-apart columns produced {} distinct tints",
        samples.len()
    );
}

#[test]
fn a_canopy_on_a_peak_is_colder_than_the_same_canopy_at_sea_level() {
    // The lapse rate, which is what stops a mountain wearing the
    // colours of the plain it rises out of.
    let world = WorldGen::new(5);
    let (temperature, _) = world.climate_column(0, 0);
    assert!(
        cooled_by_altitude(temperature, 60, 1.0) <= cooled_by_altitude(temperature, 20, 1.0),
        "altitude made the world warmer"
    );
}

#[test]
fn only_a_canopy_shivers_in_the_wind_and_a_wall_of_wattle_stands_still() {
    // **"Грани неполных блоков -- обмазанные стены дома, сухая кладка --
    // качаются на ветру, как трава."** A wattle panel lets light through
    // its rods (`BLOCK_WATTLE`'s opacity is nought), so `is_cutout` puts
    // its faces in the cut-out range -- the range the mesher used to
    // treat as "the canopy" and give every plain corner of a leaf's reach.
    // The panel's broad faces are whole cells and wear a plain coordinate,
    // so a daubed house wall shivered with the trees in a storm while the
    // log posts either side of it stood still.
    //
    // The property, asked of the mesher's real output: a corner carries a
    // reach for the wind only if what it was drawn for is a plant. Every
    // stage of a wattle panel both ways round, then every other block that
    // is drawn as faces in the cut-out range without being one -- and the
    // leaves beside them still shiver, or the test would pass on a mesher
    // that had stopped bending anything.
    use primitive_shared::build::{dried, lay};
    use primitive_shared::types::{
        block_kind, block_name, is_cutout, is_foliage, is_leafy, BLOCK_AIR, BLOCK_COBBLESTONE, BLOCK_DAUB, BLOCK_PEBBLE, BLOCK_STAKE,
        BLOCK_STICK, STAKE_UPRIGHT,
    };
    let reach = |v: &Vertex| (v.uv >> crate::engine::sway::SWAY_SHIFT) & crate::engine::sway::SWAY_STEPS;
    let swaying_in = |out: &MeshBuffers, cell: (i32, i32, i32)| -> usize {
        out.vertices
            .iter()
            .filter(|v| v.uv & FINE_UV_BIT == 0 && v.packed & TRANSLUCENT_BIT == 0 && reach(v) != 0)
            .filter(|v| {
                // A corner on the cell's boundary belongs to it: the panel's
                // faces are grown a hair past it (`BITE`).
                (0..3).all(|k| {
                    let at = [cell.0, cell.1, cell.2][k] as f32;
                    v.position[k] >= at - 0.01 && v.position[k] <= at + 1.01
                })
            })
            .count()
    };
    let mut walls = Vec::new();
    for along_x in [true, false] {
        let woven = lay(BLOCK_STAKE | STAKE_UPRIGHT, BLOCK_STICK, false, BLOCK_COBBLESTONE, along_x).unwrap().result;
        let wet = lay(woven, BLOCK_DAUB, false, BLOCK_COBBLESTONE, along_x).unwrap().result;
        walls.extend([woven, wet, dried(wet)]);
    }
    // ...and the dry stone base the report named with them, every course of
    // it: opaque, so never in the cut-out range, and asked all the same.
    let mut course = lay(BLOCK_PEBBLE, BLOCK_PEBBLE, false, BLOCK_COBBLESTONE, true).unwrap().result;
    walls.push(course);
    for _ in 0..3 {
        course = lay(course, BLOCK_PEBBLE, false, BLOCK_COBBLESTONE, true).unwrap().result;
        walls.push(course);
    }
    let still: Vec<BlockId> = primitive_shared::blocks::BLOCKS
        .iter()
        .map(|def| def.id)
        .filter(|&id| {
            is_cutout(id)
                && !is_leafy(id)
                && !is_foliage(id)
                // A crown alight is still a cell of a canopy that moves, and
                // has to bend with the leaves round it (`mesh::shivers`).
                && block_kind(id) != primitive_shared::types::BLOCK_BURNING_LEAVES
                && primitive_shared::blocks::definition(id).shape == primitive_shared::blocks::Shape::Cube
        })
        .collect();
    let mut wrong = Vec::new();
    for &block in walls.iter().chain(still.iter()) {
        let leaf = (11, 6, 8);
        let at = (6, 6, 8);
        let out = mesh_of(&cache_of(|x, y, z| match (x, y, z) {
            p if p == at => block,
            p if p == leaf => BLOCK_LEAVES,
            _ => BLOCK_AIR,
        }));
        if swaying_in(&out, leaf) == 0 {
            wrong.push(format!("the leaves beside {} stopped shivering", block_name(block_kind(block))));
        }
        let n = swaying_in(&out, at);
        if n != 0 {
            wrong.push(format!("{} ({block:#x}): {n} corners bend in the wind", block_name(block_kind(block))));
        }
    }
    assert!(wrong.is_empty(), "{} things that are not plants sway:\n{}", wrong.len(), wrong.join("\n"));
}
