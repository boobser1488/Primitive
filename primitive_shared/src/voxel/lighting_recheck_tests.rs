use super::tests_support::*;
use super::*;
use crate::types::{BLOCK_GLOWSTONE, BLOCK_LEAVES, BLOCK_STONE, BLOCK_WATER};

/// Unloading and reloading a chunk must land on the same light it
/// had before. If it doesn't, walking away and back changes how the
/// world looks -- another way "sometimes wrong" would show up.
#[test]
fn a_reloaded_chunk_lights_up_the_same_way() {
    let positions = [
        ChunkPos::new(0, 0),
        ChunkPos::new(1, 0),
        ChunkPos::new(0, 1),
    ];
    let (mut world, mut light) = {
        let mut world = World::default();
        for &p in &positions {
            world.insert(slab(p));
        }
        let mut light = LightMap::new();
        for &p in &positions {
            light.load_chunk(&world, p);
        }
        (world, light)
    };

    // Carve a lit cave that straddles the seam.
    for gx in 12..20 {
        world.set(gx, 31, 8, BLOCK_AIR);
        light.set_block(&world, gx, 31, 8, BLOCK_AIR);
    }
    world.set(18, 31, 8, BLOCK_GLOWSTONE);
    light.set_block(&world, 18, 31, 8, BLOCK_GLOWSTONE);

    let before: Vec<(u8, u8)> = (0..16)
        .map(|lx| (light.sky(lx, 31, 8), light.block(lx, 31, 8)))
        .collect();

    // Walk away and come back.
    light.unload_chunk(ChunkPos::new(0, 0));
    light.load_chunk(&world, ChunkPos::new(0, 0));

    let after: Vec<(u8, u8)> = (0..16)
        .map(|lx| (light.sky(lx, 31, 8), light.block(lx, 31, 8)))
        .collect();
    assert_eq!(before, after, "light changed after a reload");
}

#[test]
fn water_dims_light_with_depth_without_blocking_it() {
    let pos = ChunkPos::new(0, 0);
    let (mut world, mut light) = world_with(&[pos]);

    // A water column open to the sky.
    for y in 25..=30 {
        world.set(8, y, 8, BLOCK_WATER);
        light.set_block(&world, 8, y, 8, BLOCK_WATER);
    }

    let near_surface = light.sky(8, 30, 8);
    let deeper = light.sky(8, 26, 8);
    assert!(near_surface > 0, "the water surface should be lit");
    assert!(
        deeper < near_surface,
        "light must fade with depth ({near_surface} -> {deeper})"
    );
}

#[test]
fn leaves_cast_shade_rather_than_a_hard_shadow() {
    let pos = ChunkPos::new(0, 0);
    let (mut world, mut light) = world_with(&[pos]);

    // Open a shaft and cap it with leaves, versus one capped with
    // stone.
    for y in 25..=30 {
        for (x, z) in [(4, 4), (12, 12)] {
            world.set(x, y, z, BLOCK_AIR);
            light.set_block(&world, x, y, z, BLOCK_AIR);
        }
    }
    world.set(4, 30, 4, BLOCK_LEAVES);
    light.set_block(&world, 4, 30, 4, BLOCK_LEAVES);
    world.set(12, 30, 12, BLOCK_STONE);
    light.set_block(&world, 12, 30, 12, BLOCK_STONE);

    let under_leaves = light.sky(4, 29, 4);
    let under_stone = light.sky(12, 29, 12);
    assert!(
        under_leaves > 0,
        "leaves should let some daylight through, got {under_leaves}"
    );
    assert_eq!(under_stone, 0, "stone should block it entirely");
    assert!(under_leaves < MAX_LIGHT, "leaves should still dim it");
}

#[test]
fn a_light_source_at_the_very_corner_of_a_chunk_reaches_three_neighbours() {
    // Diagonal spread across a chunk corner is the fiddliest seam
    // case: it involves three other chunks at once.
    let positions = [
        ChunkPos::new(0, 0),
        ChunkPos::new(1, 0),
        ChunkPos::new(0, 1),
        ChunkPos::new(1, 1),
    ];
    let (mut world, mut light) = {
        let mut world = World::default();
        for &p in &positions {
            world.insert(slab(p));
        }
        let mut light = LightMap::new();
        for &p in &positions {
            light.load_chunk(&world, p);
        }
        (world, light)
    };

    // Hollow out the air layer around the shared corner (16, 16).
    for gx in 13..20 {
        for gz in 13..20 {
            world.set(gx, 31, gz, BLOCK_AIR);
            light.set_block(&world, gx, 31, gz, BLOCK_AIR);
        }
    }
    world.set(16, 31, 16, BLOCK_GLOWSTONE);
    let dirty = light.set_block(&world, 16, 31, 16, BLOCK_GLOWSTONE);

    for &p in &positions {
        assert!(dirty.contains(&p), "chunk {p:?} should have been relit");
    }
    assert!(light.block(14, 31, 14) > 0, "light must cross the corner");
    assert!(light.block(18, 31, 18) > 0);
}
