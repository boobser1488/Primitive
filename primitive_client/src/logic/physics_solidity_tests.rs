use super::tests::{floor_with, floor_world};
use super::*;
use primitive_shared::types::{BLOCK_SAND, BLOCK_SNOW, BLOCK_STONE, ChunkPos};

/// A stone floor at y = 0..=9 with a scattering of walls, pillars,
/// ledges and low ceilings on top of it.
///
/// Nine chunks, not one. A player let loose for ten seconds walks
/// out of a single chunk, and an unloaded chunk is *nothing* to
/// collide with -- so a one-chunk fixture tests falling out of the
/// world rather than walking into walls.
fn obstacle_course() -> ChunkManager {
    let mut chunks = ChunkManager::new(4);
    for cx in -1..=1 {
        for cz in -1..=1 {
            chunks.insert(course_chunk(ChunkPos::new(cx, cz)));
        }
    }
    chunks
}

fn course_chunk(pos: ChunkPos) -> primitive_shared::types::Chunk {
    use primitive_shared::types::{Chunk, BLOCK_AIR, CHUNK_VOLUME};
    let mut chunk = Chunk {
        pos,
        blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
    };
    for y in 0..10 {
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, y, z, BLOCK_STONE);
            }
        }
    }
    {
        let chunk = &mut chunk;
        for x in 0..16usize {
            for z in 0..16usize {
            // A cheap deterministic scatter -- the shapes matter,
            // not their distribution.
            let h = (x * 7 + z * 13) % 11;
            match h {
                0 | 1 => {
                    // A full-height pillar.
                    for y in 10..13 {
                        chunk.set(x, y, z, BLOCK_STONE);
                    }
                }
                2 => {
                    // A single block to climb, where a shallow
                    // ledge used to be. Nothing is steppable now.
                    chunk.set(x, 10, z, BLOCK_SAND);
                }
                3 => {
                    // A block with a gap over it, then a ceiling.
                    chunk.set(x, 10, z, BLOCK_STONE);
                    chunk.set(x, 12, z, BLOCK_STONE);
                }
                4 => {
                    // A one-block hole in the floor.
                    chunk.set(x, 9, z, primitive_shared::types::BLOCK_AIR);
                }
                _ => {}
                }
            }
        }
    }
    chunk
}

/// How far into a solid the collider reaches, in blocks. Zero is the
/// only acceptable answer.
fn penetration(chunks: &ChunkManager, feet: Vec3) -> f32 {
    let (min, max) = player_box(feet, UPRIGHT);
    let mut worst = 0.0f32;
    for_each_solid(chunks, min, max, |bmin, bmax| {
        // How deep the two boxes overlap on each axis; the shallowest
        // of the three is how far in the player actually is.
        let mut deepest = f32::MAX;
        for axis in 0..3 {
            let lo = min[axis].max(bmin[axis]);
            let hi = max[axis].min(bmax[axis]);
            deepest = deepest.min(hi - lo);
        }
        if deepest > 0.0 {
            worst = worst.max(deepest);
        }
    });
    worst
}

/// A tiny deterministic generator: the same walk every run, because
/// a failure nobody can reproduce is a failure nobody can fix.
pub(super) struct Wander(pub(super) u32);

impl Wander {
    pub(super) fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}

#[test]
fn grazing_two_corner_faces_pushes_out_sideways_without_lifting_standing_or_crouching_feet() {
    let mut chunks = floor_with(7, 8, BLOCK_STONE);
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    chunk.set(8, 10, 7, BLOCK_STONE);
    chunks.insert(chunk);
    for crouched in [false, true] {
        let c = 8.0 + PLAYER_HALF_WIDTH - 0.003;
        let start = Vec3::new(c, 10.0, c);
        let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
        player.at = start;
        player.crouched = crouched;
        player.escape_solids(&chunks, &[]);
        assert_eq!(player.at.y, start.y);
        assert!(player.at.distance(start) < 0.006);
        assert!(!overlaps_anything(&chunks, &[], player.at, player.span()));
        let clear = player.at;
        player.escape_solids(&chunks, &[]);
        assert_eq!(player.at, clear);
    }
}

#[test]
fn a_player_never_ends_a_frame_inside_a_wall() {
    let chunks = obstacle_course();
    let mut rng = Wander(0x5EED);

    // Several starting points, because where you enter a shape
    // decides which of its faces you meet first.
    for start in 0..12 {
        let mut player = Player::new(
            (Vec3::new(2.5 + start as f32, 13.5, 3.5 + (start % 5) as f32)).as_dvec3(),
            DEFAULT_MOVE_SPEED,
        );
        let mut dir = Vec3::X;
        for frame in 0..600 {
            if frame % 7 == 0 {
                // A new direction now and then, including into the
                // wall the player is already against.
                let angle = rng.next() * std::f32::consts::TAU;
                dir = Vec3::new(angle.cos(), 0.0, angle.sin());
            }
            // Turned back at the edge of the loaded area: past it
            // there is nothing to collide with, and a player
            // falling through *unloaded* space is a streaming
            // question rather than a collision one.
            let centre = Vec3::new(8.0, player.position.y as f32, 8.0);
            if (player.position.x - 8.0).abs() > 12.0
                || (player.position.z - 8.0).abs() > 12.0
            {
                let back = centre - player.position.as_vec3();
                dir = Vec3::new(back.x, 0.0, back.z).normalize_or_zero();
            }
            // Frame times from a fast machine to a bad hitch: a
            // sweep that only works at 60 fps is a sweep that fails
            // on somebody's laptop.
            let dt = 1.0 / 240.0 + rng.next() * 0.1;
            let jump = rng.next() > 0.85;
            player.update(&chunks, &[], dir, Vec3::X, jump, jump, rng.next() > 0.5, dt);

            let inside = penetration(&chunks, player.position.as_vec3());
            assert!(
                inside <= CONTACT_SKIN * 2.0,
                "start {start}, frame {frame}: {inside} blocks inside a wall at {:?} \
                 (velocity {:?}, grounded {})",
                player.position,
                player.velocity,
                player.grounded
            );
            assert!(
                player.position.y > -1.0,
                "start {start}, frame {frame}: fell out of the world"
            );
        }
    }
}

#[test]
fn a_player_pressed_into_a_corner_stays_out_of_both_walls() {
    // The case a one-axis-at-a-time resolver gets wrong: two walls
    // meeting, approached diagonally, so each axis is blocked by a
    // different block and the order they are resolved in decides
    // the answer.
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for y in 10..13 {
        for i in 0..8usize {
            chunk.set(8, y, i, BLOCK_STONE);
            chunk.set(i, y, 8, BLOCK_STONE);
        }
    }
    chunks.insert(chunk);

    for &speed in &[1.0f32, 6.0, 20.0] {
        let mut player = Player::new((Vec3::new(4.5, 10.0, 4.5)).as_dvec3(), speed);
        for _ in 0..240 {
            player.update(
                &chunks,
                &[],
                Vec3::new(1.0, 0.0, 1.0).normalize(),
                Vec3::X,
                false,
                false,
                true,
                1.0 / 60.0,
            );
        }
        let inside = penetration(&chunks, player.position.as_vec3());
        assert!(
            inside <= CONTACT_SKIN * 2.0,
            "at speed {speed} the player ended {inside} blocks inside the corner at {:?}",
            player.position
        );
    }
}

/// The furthest a frame may legitimately carry a player sideways.
///
/// Measured against the game's own speed limit rather than against
/// the velocity the frame started with: ground acceleration is
/// deliberately near-instant, so a player who changes direction
/// reaches full speed *within* the frame. What cannot happen is
/// exceeding the limit itself -- a sprint along one axis plus a
/// sprint along another, because the acceleration cap applies to
/// each direction separately.
fn allowed_sideways(dt: f32) -> f32 {
    DEFAULT_MOVE_SPEED * SPRINT_MULTIPLIER * std::f32::consts::SQRT_2 * dt
        + CONTACT_SKIN * 8.0
}

#[test]
fn walking_into_a_wall_never_moves_a_player_further_than_they_can_walk() {
    // The complaint this exists for: running at a wall and being
    // thrown somewhere. Walls at every angle, at every speed, with
    // ledges and layers on them, and the invariant checked on every
    // single frame -- because a teleport is not a state you can see
    // afterwards, it is a *step* you have to catch happening.
    let chunks = obstacle_course();
    let mut rng = Wander(0xC0FFEE);

    for start in 0..16 {
        let mut player = Player::new(
            (Vec3::new(3.5 + (start % 9) as f32, 13.0, 2.5 + (start % 7) as f32)).as_dvec3(),
            DEFAULT_MOVE_SPEED,
        );
        let mut dir = Vec3::X;
        for frame in 0..900 {
            if frame % 5 == 0 {
                let angle = rng.next() * std::f32::consts::TAU;
                dir = Vec3::new(angle.cos(), 0.0, angle.sin());
            }
            if (player.position.x - 8.0).abs() > 12.0
                || (player.position.z - 8.0).abs() > 12.0
            {
                let back = Vec3::new((8.0 - player.position.x) as f32, 0.0, (8.0 - player.position.z) as f32);
                dir = back.normalize_or_zero();
            }
            // A fixed step, and a short one: the distance a frame
            // may legitimately cover is proportional to it, so a
            // long frame hides exactly the jump this is looking for.
            let dt = if frame % 2 == 0 { 1.0 / 60.0 } else { 1.0 / 144.0 };
            let before = player.position;
            let jump = rng.next() > 0.85;
            player.update(&chunks, &[], dir, Vec3::X, jump, jump, true, dt);

            let sideways = Vec3::new(
                (player.position.x - before.x) as f32,
                0.0,
                (player.position.z - before.z) as f32,
            )
            .length();
            assert!(
                sideways <= allowed_sideways(dt),
                "start {start}, frame {frame}: thrown {sideways} sideways in one frame                      (a sprint covers {}) from {before:?} to {:?}",
                allowed_sideways(dt),
                player.position
            );
        }
    }
}

#[test]
fn running_at_a_flat_wall_from_every_angle_is_just_a_stop() {
    // The complaint in its plainest form: a wall, a player running
    // into it, and nothing else. A room rather than the obstacle
    // course, because a *face* behaves differently from a pillar --
    // the player slides along it, and sliding is where a resolver
    // gets to disagree with itself between one axis and the next.
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for y in 10..14 {
        for i in 0..16usize {
            chunk.set(i, y, 3, BLOCK_STONE);
            chunk.set(i, y, 12, BLOCK_STONE);
            chunk.set(3, y, i, BLOCK_STONE);
            chunk.set(12, y, i, BLOCK_STONE);
        }
    }
    chunks.insert(chunk);

    for angle_step in 0..16 {
        let angle = angle_step as f32 / 16.0 * std::f32::consts::TAU;
        let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
        for &speed in &[1.0f32, 5.5, 12.0] {
            let mut player = Player::new((Vec3::new(7.5, 10.0, 7.5)).as_dvec3(), speed);
            for frame in 0..400 {
                let dt = if frame % 3 == 0 { 1.0 / 60.0 } else { 1.0 / 300.0 };
                let before = player.position;
                player.update(&chunks, &[], dir, Vec3::X, frame % 37 == 0, false, true, dt);

                let sideways =
                    Vec3::new((player.position.x - before.x) as f32, 0.0, (player.position.z - before.z) as f32)
                        .length();
                // Air control has a cap of its own, and it does not
                // scale with the walking speed -- a very slow player
                // can still steer at `AIR_CONTROL_SPEED` in each of
                // two directions while airborne.
                let fastest = (speed * SPRINT_MULTIPLIER).max(AIR_CONTROL_SPEED);
                let budget = fastest * std::f32::consts::SQRT_2 * dt + CONTACT_SKIN * 8.0;
                assert!(
                    sideways <= budget,
                    "angle {angle_step}, speed {speed}, frame {frame}: thrown {sideways} \
                     sideways (budget {budget}) from {before:?} to {:?}",
                    player.position
                );
                assert!(
                    penetration(&chunks, player.position.as_vec3()) <= CONTACT_SKIN * 2.0,
                    "angle {angle_step}, speed {speed}, frame {frame}: inside the wall at {:?}",
                    player.position
                );
            }
        }
    }
}

#[test]
fn a_shut_door_stops_a_runner_from_either_side_at_every_angle_and_an_open_one_lets_them_through() {
    // A wall with a doorway and a door hung in it, every way round: the
    // wall runs across the way the door faces, as it does when a player
    // hangs one looking through the doorway -- across z = 8 for a door
    // facing north or south, across x = 8 for east or west. Shut, three
    // sixteenths of boards are a wall: run at from inside or out,
    // straight or glancing, at a walk or a sprint, the player never ends
    // up past it and never inside it. Open, the same run straight at the
    // doorway goes through.
    use primitive_shared::types::{door_partner, door_swung, faced, Facing, BLOCK_DOOR};
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        // Along x (the wall's own axis) and across it, as world x and z.
        let swap = matches!(facing, Facing::East | Facing::West);
        let world = |along: f32, across: f32| if swap { (across, along) } else { (along, across) };
        for open in [false, true] {
            let mut chunks = floor_world();
            let mut lower = faced(BLOCK_DOOR, facing);
            if open {
                lower = door_swung(lower);
            }
            let (_, top) = door_partner((0, 0, 0), lower).unwrap();
            // The wall through the chunks either side as well, or a
            // glancing run slides along it and round its end.
            for c in [-1, 0, 1] {
                let pos = if swap { ChunkPos::new(0, c) } else { ChunkPos::new(c, 0) };
                let mut chunk = chunks.get(pos).unwrap().clone();
                for y in 10..13 {
                    for i in 0..16usize {
                        let (x, z) = if swap { (8, i) } else { (i, 8) };
                        chunk.set(x, y, z, BLOCK_STONE);
                    }
                }
                if c == 0 {
                    let (x, z) = if swap { (8, 7) } else { (7, 8) };
                    chunk.set(x, 10, z, lower);
                    chunk.set(x, 11, z, top);
                }
                chunks.insert(chunk);
            }

            for (start, sign) in [(5.5f32, 1.0f32), (11.5, -1.0)] {
                let angles: &[f32] = if open { &[0.0] } else { &[0.0, 0.3, -0.3, 0.7, -0.7] };
                for &angle in angles {
                    let (dx, dz) = world(angle.sin(), sign * angle.cos());
                    let dir = Vec3::new(dx, 0.0, dz);
                    for &speed in &[4.3f32, 12.0] {
                        let (px, pz) = world(7.5, start);
                        let mut player = Player::new((Vec3::new(px, 10.0, pz)).as_dvec3(), speed);
                        for frame in 0..240 {
                            let dt = if frame % 3 == 0 { 1.0 / 60.0 } else { 1.0 / 300.0 };
                            player.update(&chunks, &[], dir, Vec3::X, false, false, true, dt);
                            if !open {
                                assert!(
                                    penetration(&chunks, player.position.as_vec3()) <= CONTACT_SKIN * 2.0,
                                    "{facing:?}, from {start}, angle {angle}, speed {speed}: inside the door at {:?}",
                                    player.position
                                );
                            }
                        }
                        let across = if swap { player.position.x } else { player.position.z };
                        let past = if sign > 0.0 { across > 9.0 } else { across < 8.0 };
                        assert_eq!(
                            past, open,
                            "{facing:?} {}: from {start}, angle {angle}, speed {speed}, the runner ended at {:?}",
                            if open { "open" } else { "shut" },
                            player.position
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn sliding_along_a_wall_never_makes_you_faster_than_running() {
    // The bug in its purest form, and the one that produced the
    // teleports: press almost *parallel* into a wall. The blocked
    // axis is zeroed every frame, so the "speed along the direction
    // asked for" reads near zero however fast the player is
    // actually going, and the acceleration cap keeps paying out.
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for y in 10..14 {
        for z in 0..16usize {
            chunk.set(12, y, z, BLOCK_STONE);
        }
    }
    chunks.insert(chunk);

    // A hair off parallel: almost all of the push goes into the
    // wall, and a sliver of it along the wall.
    let dir = Vec3::new(0.995, 0.0, 0.0998).normalize();
    let mut player = Player::new((Vec3::new(8.5, 10.0, 4.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let top_speed = DEFAULT_MOVE_SPEED * SPRINT_MULTIPLIER;
    for frame in 0..600 {
        // Jumping, because the ground has friction and the air does
        // not: on the ground friction bleeds the runaway away as
        // fast as it builds, and it is in the air -- hopping along a
        // wall, which is a thing players do constantly -- that it
        // has nothing to stop it.
        let jump = player.grounded;
        player.update(&chunks, &[], dir, Vec3::X, jump, jump, true, 1.0 / 60.0);
        assert!(
            player.horizontal_speed() <= top_speed + 0.01,
            "frame {frame}: sliding along the wall reached {} b/s against a sprint of                  {top_speed}",
            player.horizontal_speed()
        );
    }
}

#[test]
fn a_jump_into_a_ledge_never_claims_to_be_standing_on_it() {
    // What the server sees is what gets a player teleported: a
    // client that says "on the ground" while it is climbing, over
    // air, is a client running a flight cheat as far as the
    // anti-cheat is concerned -- and the correction it sends back is
    // the teleport. The step-up used to do exactly that when a jump
    // met a ledge.
    let chunks = floor_with(9, 8, BLOCK_SAND);
    let mut player = Player::new((Vec3::new(8.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    // Run at the ledge and jump into it.
    for frame in 0..90 {
        let jump = frame == 10;
        player.update(&chunks, &[], Vec3::X, Vec3::X, jump, jump, true, 1.0 / 60.0);
        if player.velocity.y > 0.01 {
            assert!(
                !player.grounded,
                "frame {frame}: claimed ground contact while rising at {:?}",
                player.position
            );
        }
    }
    // ...and a walker is stopped by it rather than lifted over it,
    // which is what a block being a block means. You jump, or you
    // go round.
    let mut walker = Player::new((Vec3::new(8.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..90 {
        walker.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(walker.position.x < 9.0, "walked up a whole block");
    assert!((walker.position.y - 10.0).abs() < 0.01, "rose without jumping");
}

#[test]
fn a_player_let_loose_on_real_terrain_stays_out_of_it() {
    // The obstacle course is made of the shapes I thought to build.
    // Terrain is made of the shapes the generator actually produces
    // -- overhangs, cave mouths, one-block ledges, drifts of snow on
    // slopes, gravel banks at the waterline -- and it is what
    // players walk on. Several seeds, because a seed is a world.
    use primitive_shared::worldgen::WorldGen;
    for seed in [1337u32, 7, 2024] {
        let generator = WorldGen::new(seed);
        let mut chunks = ChunkManager::new(4);
        for cx in -1..=1 {
            for cz in -1..=1 {
                chunks.insert(generator.generate_chunk(ChunkPos::new(cx, cz)));
            }
        }

        let ground = generator.height_at(8, 8) as f32 + 2.0;
        let mut rng = Wander(seed ^ 0xA11CE);
        let mut player = Player::new((Vec3::new(8.5, ground, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        let mut dir = Vec3::X;
        for frame in 0..1200 {
            if frame % 11 == 0 {
                let angle = rng.next() * std::f32::consts::TAU;
                dir = Vec3::new(angle.cos(), 0.0, angle.sin());
            }
            if (player.position.x - 8.0).abs() > 10.0
                || (player.position.z - 8.0).abs() > 10.0
            {
                let back = Vec3::new((8.0 - player.position.x) as f32, 0.0, (8.0 - player.position.z) as f32);
                dir = back.normalize_or_zero();
            }
            let dt = 1.0 / 240.0 + rng.next() * 0.06;
            let jump = rng.next() > 0.8;
            player.update(&chunks, &[], dir, Vec3::X, jump, jump, rng.next() > 0.5, dt);

            let inside = penetration(&chunks, player.position.as_vec3());
            assert!(
                inside <= CONTACT_SKIN * 2.0,
                "seed {seed}, frame {frame}: {inside} blocks inside the world at {:?}",
                player.position
            );
        }
    }
}

#[test]
fn standing_still_comes_to_rest_instead_of_bobbing() {
    // "Проваливается в блоки и выскакивает на них": a player who is
    // not moving must not move. Anything that lowers the ground
    // under somebody and anything that lifts them back onto it are
    // two halves of a loop, and a loop that closes is a player
    // sinking and popping out, over and over, standing still.
    use primitive_shared::worldgen::WorldGen;
    for seed in [1337u32, 7, 2024] {
        let generator = WorldGen::new(seed);
        let mut chunks = ChunkManager::new(4);
        for cx in -1..=1 {
            for cz in -1..=1 {
                chunks.insert(generator.generate_chunk(ChunkPos::new(cx, cz)));
            }
        }
        for spot in 0..24 {
            let (x, z) = (4.5 + (spot % 8) as f32, 4.5 + (spot / 8) as f32);
            let ground = generator.height_at(x.floor() as i32, z.floor() as i32) as f32 + 3.0;
            let mut player = Player::new((Vec3::new(x, ground, z)).as_dvec3(), DEFAULT_MOVE_SPEED);
            // Land, and let everything that settles finish settling
            // -- snow is meant to give way underfoot, and that is
            // not what this is looking for.
            for _ in 0..600 {
                player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
            }
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for _ in 0..300 {
                player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
                lo = lo.min(player.position.y as f32);
                hi = hi.max(player.position.y as f32);
            }
            assert!(
                hi - lo < 0.01,
                "seed {seed}, standing at ({x}, {z}): bobbing {} blocks, \
                 between y={lo} and y={hi}",
                hi - lo
            );
        }
    }
}

#[test]
fn a_step_too_short_to_be_blocked_is_still_blocked() {
    // The creep that fed the catapult. The sweep used to want the
    // obstacle to be a contact skin *nearer* than the move before
    // it counted as blocking -- which says that a move shorter than
    // the skin can never be blocked by anything at all. A player
    // pressed into a wall asks for exactly that on the blocked axis
    // every frame, because the axis was zeroed the frame before.
    let chunks = floor_with(9, 8, BLOCK_STONE);
    // A fifth of a millimetre into the block's -X face: past the
    // tolerance `for_each_solid` spends on "touching", so the
    // column is genuinely in range.
    let feet = Vec3::new(9.0002 - PLAYER_HALF_WIDTH, 10.0, 8.5);
    let hit = sweep_axis(&chunks, &[], feet, UPRIGHT, CONTACT_SKIN / 4.0, X);
    assert!(hit.blocked, "a very short step into a wall was not blocked");
    assert_eq!(hit.allowed, 0.0, "allowed {} further in", hit.allowed);
}

#[test]
fn a_hairs_breadth_inside_a_wall_is_a_nudge_aside_not_a_climb_onto_it() {
    // The other half. Being buried in a block that arrived around
    // you is worth standing on top of; being a fifth of a
    // millimetre into the side of one you walked up against is
    // worth a nudge of a fifth of a millimetre. Answering the
    // second with the first is a free metre of climb for touching a
    // wall -- and it is what "выскакивает на них" was.
    let chunks = floor_with(9, 8, BLOCK_STONE);
    let mut player = Player::new((Vec3::new(9.0002 - PLAYER_HALF_WIDTH, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    assert!(
        player.position.y < 10.5,
        "climbed onto the block it was barely touching: y={}",
        player.position.y
    );
    assert!(
        penetration(&chunks, player.position.as_vec3()) <= CONTACT_SKIN * 2.0,
        "left inside the wall at {:?}",
        player.position
    );
}

/// Where along the cell a north-facing rack's poles stand, read off
/// `assets/models/misc/drying_rack.bbmodel` -- and asserted against
/// `types::collision_depth`, so that a model moved without moving
/// the collider fails here rather than in a player's camp.
const RACK_FRAME: (f32, f32) = (7.0 / 16.0, 9.5 / 16.0);

/// **"У сушилки для кожи коллизия как у блока полного, хотя она
/// меньше."**
///
/// A rack is a square of poles standing on end, two and a half
/// sixteenths deep in the middle of its cell -- and the collider
/// built its own box out of `collision_height` and two literal
/// ones, so it was a metre of stone in every direction. A tanner
/// was stopped an arm's length short of a frame they could see
/// straight through, and could not walk *along* a row of their own
/// racks at all.
///
/// The height is not what was wrong. The argument for the full cell
/// is in `blocks.rs` and still stands: a frame is walked round, not
/// stepped over. What this holds down is the footprint.
#[test]
fn a_tanner_walks_up_to_a_drying_rack_instead_of_stopping_a_cell_short() {
    use primitive_shared::types::{
        collision_depth, faced, Facing, BLOCK_DRYING_RACK,
    };

    let rack = faced(BLOCK_DRYING_RACK, Facing::North);
    assert_eq!(
        collision_depth(rack),
        Some(RACK_FRAME),
        "the frame moved and this test's arithmetic did not"
    );
    let chunks = floor_with(8, 8, rack);

    // Walking at the frame, from the cell in front of it.
    let mut player = Player::new((Vec3::new(8.5, 10.0, 6.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..120 {
        player.update(&chunks, &[], Vec3::Z, Vec3::Z, false, false, false, 1.0 / 60.0);
    }
    let stopped = player.position.z;
    let poles = 8.0 + RACK_FRAME.0 - PLAYER_HALF_WIDTH;
    assert!(
        (stopped - f64::from(poles)).abs() < 0.05,
        "stopped at z={stopped}; the poles are at {poles} and the cell wall at \
         {}, which is where a full block would have stopped them",
        8.0 - PLAYER_HALF_WIDTH,
    );
}

/// ...and the other half, which is the half a lazy fix would fail.
///
/// Shrinking the box on *both* horizontal axes would pass the test
/// above and still be wrong: what a player actually wants is to walk
/// along the front of a row of racks, and that is a move *across*
/// the frame's thin axis rather than into it. A frame that keeps a
/// full-cell footprint on the wide axis is still a wall to that
/// walk.
#[test]
fn a_row_of_drying_racks_can_be_walked_along_rather_than_only_faced() {
    use primitive_shared::types::{faced, Facing, BLOCK_DRYING_RACK};

    let chunks = floor_with(8, 8, faced(BLOCK_DRYING_RACK, Facing::North));
    // Hugging the frame: the collider spans 7.75..8.35 on z, which
    // is inside the rack's own cell and clear of the poles at
    // 8.4375. Under a full-cell box this was a wall at x = 7.7.
    let mut player = Player::new((Vec3::new(5.5, 10.0, 8.05)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..120 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(
        player.position.x > 9.5,
        "walking along the rack got as far as x={} and no further",
        player.position.x,
    );
    assert!(
        (player.position.z - 8.05).abs() < 0.05,
        "walking along the rack pushed the player sideways to z={}",
        player.position.z,
    );
}

/// A rack turned a quarter turn turns the side you are stopped on.
///
/// A box that ignored the facing would pass both tests above and
/// still put the wall at right angles to the poles a player is
/// looking at, which is worse than the full cell was: at least a
/// full cell was wrong in a way that matched every rotation.
#[test]
fn turning_a_drying_rack_turns_the_side_a_player_is_stopped_on() {
    use primitive_shared::types::{faced, Facing, BLOCK_DRYING_RACK};

    for (facing, thin) in [
        (Facing::North, Z),
        (Facing::East, X),
        (Facing::South, Z),
        (Facing::West, X),
    ] {
        let block = faced(BLOCK_DRYING_RACK, facing);
        let chunks = floor_with(8, 8, block);
        let wide = if thin == X { Z } else { X };
        // The near face read back rather than worked out here. The
        // frame stands at 7..9.5 of sixteen, which is not centred in
        // its cell, so a half turn shifts it half a sixteenth --
        // arithmetic worth having in one place and not two.
        let (bmin, _) =
            primitive_shared::geometry::block_box(block, 8, 10, 8).expect("a rack is solid");
        // Standing a hair off the frame's near face, walking on.
        let mut feet = Vec3::new(8.5, 10.0, 8.5);
        feet[thin] = bmin[thin] - PLAYER_HALF_WIDTH - 1e-3;
        assert!(
            sweep_axis(&chunks, &[], feet, UPRIGHT, 0.2, thin).blocked,
            "{facing:?}: walking into the poles was not stopped",
        );
        // ...and the same hair off the frame, walking along it.
        assert!(
            !sweep_axis(&chunks, &[], feet, UPRIGHT, 0.2, wide).blocked,
            "{facing:?}: walking along the poles was stopped",
        );
    }
}

#[test]
fn ground_that_is_not_moving_never_lifts_anyone_more_than_a_step() {
    // "Проваливается в блоки и выскакивает на них."
    //
    // Snow gives way underfoot and springs back, which means the
    // ground under a player genuinely moves -- and a surface rising
    // under somebody is indistinguishable from a step up, so
    // `settle_onto_step` lifts them onto it. That lift is a
    // ratchet: each one raises the feet, and raised feet bring the
    // next thing along within the step budget. Walk the edge of a
    // drift and it climbs you out of the snow and onto the rock
    // beside it, half a metre at a time, over and over.
    //
    // The invariant that catches it: on ground that nobody is
    // editing, with no jump pressed, nothing may raise a player
    // further in one frame than they could step. A rise past that
    // is the escape hatch firing on ordinary terrain, which is
    // what being flung out of a drift actually was.
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    // Drifts of every depth, half-block ledges, whole blocks and
    // holes, jumbled together: the drift edges are the case, and a
    // field of nothing but snow has no edges.
    for z in 0..16usize {
        for x in 0..16usize {
            match (x * 7 + z * 13) % 9 {
                0..=3 => chunk.set(x, 10, z, BLOCK_SNOW),
                4..=5 => chunk.set(x, 10, z, BLOCK_SAND),
                6 => chunk.set(x, 10, z, BLOCK_STONE),
                _ => {} // a hole down to the floor
            }
        }
    }
    chunks.insert(chunk);

    let mut rng = Wander(0xD1B5);
    for start in 0..8 {
        let mut player = Player::new(
            (Vec3::new(5.5 + start as f32, 14.0, 6.5)).as_dvec3(),
            DEFAULT_MOVE_SPEED,
        );
        for _ in 0..240 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        let mut dir = Vec3::X;
        for frame in 0..900 {
            if frame % 9 == 0 {
                let angle = rng.next() * std::f32::consts::TAU;
                dir = Vec3::new(angle.cos(), 0.0, angle.sin());
            }
            if (player.position.x - 8.0).abs() > 6.0 || (player.position.z - 8.0).abs() > 6.0 {
                let back = Vec3::new((8.0 - player.position.x) as f32, 0.0, (8.0 - player.position.z) as f32);
                dir = back.normalize_or_zero();
            }
            let before = player.position.y;
            // Never jumping: every metre gained here was given to
            // the player by the collider rather than taken by them.
            player.update(&chunks, &[], dir, Vec3::X, false, false, false, 1.0 / 60.0);
            let rose = player.position.y - before;
            assert!(
                rose <= f64::from(PLAYER_STEP_HEIGHT + CONTACT_SKIN * 4.0),
                "start {start}, frame {frame}: lifted {rose} blocks in one frame                      (a step is {PLAYER_STEP_HEIGHT}) to {:?}",
                player.position
            );
        }
    }
}

#[test]
fn a_seam_with_an_unloaded_chunk_beyond_it_moves_nobody() {
    // The regression that made this rule a rule: while a chunk is
    // still on its way, the collider spans loaded and unloaded
    // columns at once -- which happens every time anybody walks
    // across a seam. Nothing about that may move the player, and in
    // particular `escape_solids` must not treat the missing side as
    // something to be pushed out of.
    let mut chunks = ChunkManager::new(4);
    chunks.insert(course_chunk(ChunkPos::new(0, 0)));

    // Standing at the very edge of the loaded chunk, with the next
    // one not yet arrived.
    let mut player = Player::new((Vec3::new(15.9, 13.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..120 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    let settled = player.position;
    for _ in 0..120 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        assert!(
            (player.position.x - settled.x).abs() < 1e-3
                && (player.position.z - settled.z).abs() < 1e-3,
            "standing still at a seam moved the player from {settled:?} to {:?}",
            player.position
        );
    }
}

#[test]
fn a_wall_that_appears_around_a_player_pushes_them_out_rather_than_swallowing_them() {
    // Terrain arrives late, another player builds, sand falls: a
    // solid block can appear where the player already is, and the
    // frame after it must not leave them able to walk *through* it.
    let mut chunks = floor_world();
    let mut player = Player::new((Vec3::new(8.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);

    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for y in 10..12 {
        chunk.set(8, y, 8, BLOCK_STONE);
    }
    chunks.insert(chunk);

    // Walk hard into where the block now is for a second.
    for _ in 0..60 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, true, 1.0 / 60.0);
    }
    // Being pushed out is fine; being inside it is not.
    let inside = penetration(&chunks, player.position.as_vec3());
    assert!(
        inside <= 0.6,
        "buried in a block that appeared around them: {inside} at {:?}",
        player.position
    );
}
