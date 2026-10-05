use super::*;
use primitive_shared::types::{ChunkPos, BLOCK_WATER};
use primitive_shared::worldgen::{WorldGen, SEA_LEVEL};

/// Finds a column of open water somewhere in the world, and returns
/// it with its own chunk and all eight neighbours loaded.
///
/// The search sweeps a wide area of chunks rather than just the ones
/// around the origin. Oceans come from the generator's lowest-frequency
/// field, so they are hundreds of blocks across and hundreds of blocks
/// apart -- whether one happens to sit on the origin is down to the
/// seed, and a test that assumed it did was testing the seed.
fn ocean_column(seed: u32) -> Option<(ChunkManager, i32, i32)> {
    let generator = WorldGen::new(seed);

    // Deep enough that the player cannot simply stand on the bottom.
    let is_open_water = |gx: i32, gz: i32| {
        let column_top = generator.height_at(gx, gz);
        column_top <= SEA_LEVEL - 4
    };

    for cx in -24..=24 {
        for cz in -24..=24 {
            let centre_x = cx * 16 + 8;
            let centre_z = cz * 16 + 8;
            if !is_open_water(centre_x, centre_z) {
                continue;
            }

            let mut cm = ChunkManager::new(4);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    cm.insert(generator.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
                }
            }

            // Confirm against the generated blocks, not just the
            // height field: the surface must be water with air over
            // it, and there must be real depth underneath.
            let surface = cm.block_at(centre_x, SEA_LEVEL, centre_z);
            let above = cm.block_at(centre_x, SEA_LEVEL + 1, centre_z);
            let deep = (1..=3)
                .all(|d| cm.block_at(centre_x, SEA_LEVEL - d, centre_z) == Some(BLOCK_WATER));
            if surface == Some(BLOCK_WATER)
                && above == Some(primitive_shared::types::BLOCK_AIR)
                && deep
            {
                return Some((cm, centre_x, centre_z));
            }
        }
    }
    None
}

#[test]
fn you_cannot_stand_on_the_surface_of_a_real_ocean() {
    let mut found_any = false;
    for seed in [1337u32, 42, 7, 2024] {
        let Some((chunks, gx, gz)) = ocean_column(seed) else {
            continue;
        };
        found_any = true;

        // Drop in from just above the surface, walking forward the
        // whole time -- the way a player runs off a beach.
        let mut player = Player::new(
            (Vec3::new(gx as f32 + 0.5, SEA_LEVEL as f32 + 2.0, gz as f32 + 0.5)).as_dvec3(),
            DEFAULT_MOVE_SPEED,
        );
        for _ in 0..180 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        }

        assert!(
            player.in_water,
            "seed {seed}: player at ({gx},{gz}) never entered the water (y={})",
            player.position.y
        );
        assert!(
            player.position.y < f64::from(SEA_LEVEL as f32),
            "seed {seed}: player is standing on the water surface at y={}",
            player.position.y
        );
    }
    assert!(found_any, "no ocean column found in any test seed");
}

#[test]
fn the_seabed_still_stops_you() {
    // The other half of the bug: going down must not continue
    // through the floor of the ocean.
    //
    // The player has to *swim* down now -- buoyancy floats anyone
    // who presses nothing -- which is what makes this a test of the
    // dive against real terrain rather than of gravity. Steeply
    // down, but not exactly vertical: the camera cannot point
    // exactly vertically either.
    let Some((chunks, gx, gz)) = ocean_column(1337) else {
        return;
    };
    let down = Vec3::new(0.17, -0.985, 0.0).normalize();
    let mut player = Player::new(
        (Vec3::new(gx as f32 + 0.5, SEA_LEVEL as f32 + 2.0, gz as f32 + 0.5)).as_dvec3(),
        DEFAULT_MOVE_SPEED,
    );
    for _ in 0..600 {
        player.update(&chunks, &[], Vec3::X, down, false, false, false, 1.0 / 60.0);
    }
    assert!(player.position.y > 0.0, "player fell through the seabed");
    assert!(player.grounded, "player never reached the bottom");
}
