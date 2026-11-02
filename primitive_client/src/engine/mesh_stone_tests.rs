//! The lumps of rubble a dig drops and the pebbles on a path: their shapes,
//! which shape a lump is, and which rock it wears (`lump_block`,
//! `pebble_block`).

use super::*;
use crate::engine::texture::FaceLayers;
use primitive_shared::ground::ROCKS;
use primitive_shared::types::{BLOCK_PEBBLE, BLOCK_STONE_CHIPS};

fn lump_of(rock: usize) -> BlockId {
    primitive_shared::build::handful_of(ROCKS[rock].cobble).expect("cobble comes in handfuls")
}

/// The least and greatest corner of a shape, in sixteenths.
fn extent_of(shape: &[([f32; 3], [f32; 3])]) -> ([f32; 3], [f32; 3]) {
    shape.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), (from, to)| {
        (std::array::from_fn(|a| lo[a].min(from[a])), std::array::from_fn(|a| hi[a].max(to[a])))
    })
}

/// **The two shapes after the first are lumps, not stairs**: no box of
/// either lies inside another across both x and z, which is the one way a
/// box set on a box reads as a step up. The slab and the wedge they replace
/// were built that way and the owner saw stairs in both. The first, the
/// broken block, is the shape that was liked as it is drawn -- its ridge
/// stands inside its body -- and it is not held to this.
#[test]
fn the_boulder_and_the_fragment_have_no_box_set_inside_another() {
    for (shape, boxes) in LUMPS.iter().enumerate().skip(1) {
        for (i, (a_from, a_to)) in boxes.iter().enumerate() {
            for (j, (b_from, b_to)) in boxes.iter().enumerate() {
                let inside = |axis: usize| b_from[axis] >= a_from[axis] && b_to[axis] <= a_to[axis];
                assert!(
                    i == j || !(inside(0) && inside(2)),
                    "lump shape {shape}: box {j} stands inside box {i}, a step up rather than a lump"
                );
            }
        }
    }
}

/// **Three outlines, not three textures**: the squat boulder covers the
/// most ground and stands no taller than the block, and the fragment is the
/// longest for its width -- so the three are told apart at the distance a
/// dropped thing is seen from.
#[test]
fn the_boulder_covers_the_most_ground_and_the_fragment_is_the_longest() {
    let span = |shape: usize| {
        let (lo, hi) = extent_of(LUMPS[shape]);
        let (w, h, d) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
        (w * d, h, w.max(d) / w.min(d))
    };
    let (block, boulder, fragment) = (span(0), span(1), span(2));
    assert!(boulder.0 > block.0 && boulder.0 > fragment.0, "the boulder does not cover the most ground: {block:?} {boulder:?} {fragment:?}");
    assert!(boulder.1 < block.1, "the boulder stands as tall as the block: {block:?} {boulder:?}");
    assert!(fragment.2 > block.2 && fragment.2 > boulder.2, "the fragment is not the longest: {block:?} {boulder:?} {fragment:?}");
}

/// A lump lying on the ground keeps its shape for as long as it lies
/// there, and the ids the server hands out in a row come out as every shape
/// -- lumps dropped one after another are not the same stone.
#[test]
fn a_dropped_lump_keeps_its_shape_and_ids_in_a_row_are_every_shape() {
    for id in 0..64u64 {
        assert_eq!(dropped_lump_shape(id), dropped_lump_shape(id), "entity {id} changed shape");
    }
    let shapes: std::collections::HashSet<usize> = (100..106u64).map(dropped_lump_shape).collect();
    assert_eq!(shapes.len(), LUMPS.len(), "six lumps in a row were not every shape: {shapes:?}");
}

/// A lump in the hand is its rock's shape every time it is taken out, and
/// three rocks side by side show all three.
#[test]
fn a_lump_in_the_hand_is_the_same_shape_for_its_rock_every_time() {
    assert_eq!(held_lump_shape(lump_of(3)), held_lump_shape(lump_of(3)));
    let shapes: std::collections::HashSet<usize> = (0..3).map(|r| held_lump_shape(lump_of(r))).collect();
    assert_eq!(shapes.len(), LUMPS.len(), "three rocks held three ways was {shapes:?}");
}

/// **A lump and a pebble are their own rock**, granite's face on a granite
/// lump and basalt's on a basalt pebble -- in the hand, dropped and lying
/// alike, since all three are these emitters.
#[test]
fn a_lump_and_a_pebble_wear_their_own_rocks_face() {
    let layers = FaceLayers::numbered_for_test();
    for (r, rock) in ROCKS.iter().enumerate() {
        let face = layers.layer_for_face(rock.stone, 0);
        let (mut lump, mut pebble, mut i) = (Vec::new(), Vec::new(), Vec::new());
        lump_block([0.0; 3], lump_of(r), 1, &layers, 0x0F, &mut lump, &mut i);
        pebble_block([0.0; 3], 0, false, rock.pebble, &layers, 0x0F, &mut pebble, &mut i);
        for (name, v) in [("lump", lump), ("pebble", pebble)] {
            assert!(!v.is_empty(), "the {name} of rock {r} drew nothing");
            assert!(v.iter().all(|vertex| vertex.tex_layer() == face), "the {name} of rock {r} is not dressed in its rock's face");
        }
    }
    assert_ne!(layers.layer_for_face(ROCKS[3].stone, 0), layers.layer_for_face(ROCKS[4].stone, 0), "granite and basalt share a picture");
}

/// The stones of a pebble cell lie inside it and apart from one another:
/// two stones in one place would be faces fighting, and a stone over the
/// edge of its cell would be cut by the next.
#[test]
fn a_pebble_cells_stones_lie_apart_inside_their_cell() {
    for (n, &([x, z], [w, h, d])) in PEBBLES.iter().enumerate() {
        assert!(x >= 0.0 && z >= 0.0 && x + w <= 16.0 && z + d <= 16.0 && h <= 16.0, "stone {n} leaves its cell");
        for &([ox, oz], [ow, _, od]) in &PEBBLES[n + 1..] {
            let apart = x + w <= ox || ox + ow <= x || z + d <= oz || oz + od <= z;
            assert!(apart, "stone {n} lies in another");
        }
    }
}

/// **A pebble lying in the world has no underside** -- it lies on the ground
/// and an underside there could only fight the ground's top -- and one held
/// or dropped has one, since it is seen from below.
#[test]
fn a_pebble_lying_has_no_underside_and_a_carried_one_has() {
    let layers = FaceLayers::empty_for_test();
    let undersides = |lying: bool| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        pebble_block([0.0; 3], 0, lying, BLOCK_PEBBLE, &layers, 0x0F, &mut v, &mut i);
        v.chunks_exact(4).filter(|quad| quad.iter().all(|vertex| vertex.position[1] < 0.01)).count()
    };
    assert_eq!(undersides(true), 0, "a pebble lying draws its underside");
    assert!(undersides(false) > 0, "a pebble in the hand has no underside");
}

/// A lump of rubble and a pebble are carried and dropped as their models,
/// not as their icons cut into a plate -- the plate of a heap of grit is the
/// powder the owner reported.
#[test]
fn a_lump_and_a_pebble_are_carried_as_models() {
    let layers = FaceLayers::empty_for_test();
    for block in [BLOCK_STONE_CHIPS, lump_of(3), BLOCK_PEBBLE, ROCKS[6].pebble] {
        assert!(has_carried_model(block), "{block} has no model of its own");
        let (mut v, mut i) = (Vec::new(), Vec::new());
        assert!(carried_model(block, &layers, &mut v, &mut i) && !v.is_empty(), "{block} drew no model");
    }
}

/// **A path of pebbles is not one stamp**: every cell turns its stones a
/// quarter by where it lies, as the mesher lays them (`build_mesh`), so a
/// row of pebble cells shows its big stone in more than one corner.
#[test]
fn pebble_cells_are_not_all_laid_the_same_way_round() {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, CHUNK_VOLUME};
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for x in 0..8 {
        blocks[Chunk::index(x, 0, 0)] = BLOCK_DIRT;
        blocks[Chunk::index(x, 1, 0)] = BLOCK_PEBBLE;
    }
    let mut manager = ChunkManager::new(4);
    manager.insert(Chunk { pos: ChunkPos::new(0, 0), blocks });
    let mut light = LightMap::new();
    light.load_chunk(&manager, ChunkPos::new(0, 0));
    let mut cache = Neighbourhood::default();
    cache.fill(ChunkPos::new(0, 0), &manager, &light);
    let mut out = MeshBuffers::default();
    build_mesh(ChunkPos::new(0, 0), &cache, &FaceLayers::empty_for_test(), &primitive_shared::worldgen::WorldGen::new(0), &mut out);
    // Where in each cell the tallest point stands: the big stone's crown.
    let mut crowns = std::collections::HashSet::new();
    for x in 0..8 {
        let in_cell = out.vertices.iter().filter(|v| v.position[1] > 1.0 && v.position[0] >= x as f32 && v.position[0] < x as f32 + 1.0);
        let top = in_cell.clone().map(|v| v.position[1]).fold(f32::MIN, f32::max);
        let crown = in_cell.filter(|v| v.position[1] == top).map(|v| ((v.position[0] - x as f32) * 2.0) as i32 * 2 + (v.position[2] * 2.0) as i32).min();
        crowns.insert(crown);
    }
    assert!(crowns.len() > 1, "eight pebble cells were all laid the same way round");
}
