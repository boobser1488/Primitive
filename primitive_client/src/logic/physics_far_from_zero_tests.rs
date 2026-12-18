use super::*;
use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_VOLUME};

/// Where each test is run, in chunks: home, a million blocks out either
/// way, and ten million -- past where an `f32` has any fraction at all.
const OUT: [(i32, i32); 5] = [(0, 0), (62_500, 62_500), (-62_500, 62_500), (625_000, -625_000), (-625_000, -625_000)];

/// A stone floor at y 0..=9 and a stone wall round the middle chunk at
/// its cells 3 and 12, in the nine chunks round `(cx, cz)`.
fn room(cx: i32, cz: i32) -> ChunkManager {
    let mut chunks = ChunkManager::new(4);
    let mut floor = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..10 {
        for z in 0..16 {
            for x in 0..16 {
                floor[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
        }
    }
    for dz in -1..=1 {
        for dx in -1..=1 {
            let mut blocks = floor.clone();
            if dx == 0 && dz == 0 {
                for y in 10..14 {
                    for i in 0..16 {
                        for (x, z) in [(i, 3), (i, 12), (3, i), (12, i)] {
                            blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                        }
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx + dx, cz + dz), blocks });
        }
    }
    chunks
}

fn corner(cx: i32, cz: i32) -> DVec3 {
    DVec3::new(f64::from(cx) * 16.0, 0.0, f64::from(cz) * 16.0)
}

/// A walk about the room at an uneven frame rate -- sneaking, sprinting,
/// jumping, into the walls and along them -- as the feet measured from
/// the room's corner after every frame.
fn walk(cx: i32, cz: i32) -> Vec<DVec3> {
    let chunks = room(cx, cz);
    let start = corner(cx, cz) + DVec3::new(7.5, 10.0, 7.5);
    let mut player = Player::new(start, 5.5);
    let mut trace = Vec::new();
    for frame in 0..900 {
        let angle = (frame / 60) as f32 * 1.1;
        let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
        player.speed_scale = if (frame / 90) % 3 == 0 { 0.3 } else { 1.0 };
        let dt = [1.0 / 60.0, 1.0 / 144.0, 1.0 / 37.0][frame % 3];
        player.update(&chunks, &[], dir, Vec3::X, frame % 71 == 0, false, frame % 5 == 0, dt);
        trace.push(player.position - corner(cx, cz));
    }
    trace
}

/// **The mechanism, stated as arithmetic.** A sneaking step a million
/// blocks out is lost in `f32` and kept in `f64`.
#[test]
fn a_sneaking_step_a_million_blocks_out_is_lost_in_f32_and_kept_in_f64() {
    let (at, step) = (1_000_000.5f32, 0.03f32);
    assert_eq!(at + step, at, "the premise: an f32 out there has no room for a step");
    assert!(((1_000_000.5f64 + f64::from(step)) - 1_000_000.53).abs() < 1e-6);
}

/// **The same walk, to the last bit, wherever the room is.** Every frame
/// is worked out from the corner of the block the feet are in, so the
/// numbers the collider sees are the same numbers at home and ten
/// million blocks out -- and a difference here is a player who walks,
/// jumps or stops at a wall differently for being far away.
#[test]
fn a_walk_far_from_zero_is_the_walk_it_is_at_home() {
    let home = walk(0, 0);
    let moved = home.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert!(moved > 800, "the walk at home hardly moved ({moved} frames of 900)");
    for (cx, cz) in OUT.into_iter().skip(1) {
        let far = walk(cx, cz);
        for (frame, (a, b)) in home.iter().zip(&far).enumerate() {
            assert!(
                (*a - *b).abs().max_element() < 1e-6,
                "chunk ({cx}, {cz}), frame {frame}: at home the feet were at {a:?} from the corner, out there at {b:?}"
            );
        }
    }
}

/// A wall is met at its face, a long way out as at home: run at it for a
/// second from every side and the collider ends flush with the stone and
/// not a sixteenth into it or short of it.
#[test]
fn a_wall_far_from_zero_stops_a_player_at_its_face() {
    for (cx, cz) in OUT {
        let chunks = room(cx, cz);
        for (dir, face) in [(Vec3::X, 12.0 - f64::from(PLAYER_HALF_WIDTH)), (-Vec3::X, 4.0 + f64::from(PLAYER_HALF_WIDTH))] {
            let mut player = Player::new(corner(cx, cz) + DVec3::new(7.5, 10.0, 7.5), 5.5);
            for _ in 0..120 {
                player.update(&chunks, &[], dir, Vec3::X, false, false, true, 1.0 / 60.0);
            }
            let x = player.position.x - corner(cx, cz).x;
            assert!(
                (x - face).abs() < 2e-3,
                "chunk ({cx}, {cz}), running {dir:?}: stopped at {x} from the corner, the face is at {face}"
            );
            assert!(player.grounded, "chunk ({cx}, {cz}): not standing on the floor");
        }
    }
}

/// The crosshair picks the same block a long way out: a ray down at the
/// floor from a hair inside a cell's edge.
#[test]
fn a_ray_far_from_zero_picks_the_block_it_picks_at_home() {
    for (cx, cz) in OUT {
        let chunks = room(cx, cz);
        let (bx, bz) = (cx * 16 + 6, cz * 16 + 9);
        let eye = corner(cx, cz) + DVec3::new(6.97, 11.62, 9.02);
        let hit = raycast_block(&chunks, eye, Vec3::new(0.0, -1.0, 0.0), 5.0);
        assert_eq!(hit, Some(((bx, 9, bz), (bx, 10, bz))), "chunk ({cx}, {cz})");
    }
}
