use super::*;
use primitive_shared::types::{
    Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, BLOCK_WATER, CHUNK_VOLUME,
};

/// A floor with water filling y = 10..=19 over it.
pub fn lake_world() -> ChunkManager {
    world_of(|y| {
        if y < 10 {
            BLOCK_STONE
        } else if y < 20 {
            BLOCK_WATER
        } else {
            BLOCK_AIR
        }
    })
}

// ------------------------------------------------------- flight

/// A flying player in mid-air, with nothing pressed.
fn flyer(at: Vec3) -> Player {
    let mut player = Player::new(at.as_dvec3(), 5.5);
    player.set_flying(true, 12.0);
    player
}

/// One second of pressing whatever the caller says.
fn fly_for(chunks: &ChunkManager, player: &mut Player, climb: f32, dir: Vec3, seconds: f32) {
    let step = 1.0 / 60.0;
    let mut left = seconds;
    while left > 0.0 {
        player.climb = climb;
        player.update(chunks, &[], dir, Vec3::X, false, false, false, step);
        left -= step;
    }
}

/// The whole point: gravity does not apply.
#[test]
fn a_flying_player_does_not_fall() {
    let chunks = floor_world();
    let mut player = flyer(Vec3::new(8.0, 40.0, 8.0));
    fly_for(&chunks, &mut player, 0.0, Vec3::ZERO, 3.0);
    assert!(
        (player.position.y - 40.0).abs() < 0.05,
        "drifted to {} instead of holding 40",
        player.position.y
    );
}

#[test]
fn a_flying_player_rises_and_descends_on_command() {
    let chunks = floor_world();

    let mut up = flyer(Vec3::new(8.0, 40.0, 8.0));
    fly_for(&chunks, &mut up, 1.0, Vec3::ZERO, 1.0);
    assert!(up.position.y > 45.0, "only reached {}", up.position.y);

    let mut down = flyer(Vec3::new(8.0, 40.0, 8.0));
    fly_for(&chunks, &mut down, -1.0, Vec3::ZERO, 1.0);
    assert!(down.position.y < 35.0, "only reached {}", down.position.y);
}

/// A flyer reaches **the speed they were granted**, not whatever
/// falls out of an acceleration fighting a drag. That was the first
/// attempt and `/fly 12` flew at eight -- see `FLY_RESPONSE_SECONDS`.
#[test]
fn a_flyer_reaches_the_speed_it_was_given() {
    let chunks = floor_world();
    let mut player = flyer(Vec3::new(8.0, 40.0, 8.0));
    fly_for(&chunks, &mut player, 0.0, Vec3::X, 1.0);
    let speed = player.velocity.length();
    assert!(
        (speed - 12.0).abs() < 0.2,
        "asked for 12 blocks a second and got {speed}"
    );
}

/// ...and letting go stops you where you are. Without this a player
/// who reached top speed would keep it forever and every arrival
/// would be a collision.
#[test]
fn letting_go_of_everything_stops_a_flyer() {
    let chunks = floor_world();
    let mut player = flyer(Vec3::new(8.0, 40.0, 8.0));
    fly_for(&chunks, &mut player, 0.0, Vec3::X, 1.0);
    assert!(player.velocity.length() > 5.0, "never got going");
    fly_for(&chunks, &mut player, 0.0, Vec3::ZERO, 0.5);
    assert!(
        player.velocity.length() < 0.5,
        "still moving at {}",
        player.velocity.length()
    );
}

/// Flight is not standing on something, even at ground level. If it
/// were, a hovering player would get footsteps and a jump.
#[test]
fn a_flyer_at_ground_level_is_never_grounded() {
    let chunks = floor_world();
    let mut player = flyer(Vec3::new(8.0, 10.0, 8.0));
    fly_for(&chunks, &mut player, -1.0, Vec3::X, 1.0);
    assert!(!player.grounded, "a flyer was called grounded");
}

/// Flight is not noclip. The two are separate powers on purpose --
/// see the note in `update`.
#[test]
fn a_flyer_cannot_fly_through_rock() {
    let chunks = floor_world();
    let mut player = flyer(Vec3::new(8.0, 12.0, 8.0));
    fly_for(&chunks, &mut player, -1.0, Vec3::ZERO, 2.0);
    assert!(
        player.position.y >= 9.9,
        "sank to {} -- through the floor",
        player.position.y
    );
}

/// Switching it off drops you. Not to the ground -- from wherever
/// you were, at whatever speed gravity gives you, which is the
/// honest behaviour and the one that cannot be used to cross a gap
/// for free.
#[test]
fn leaving_flight_starts_a_fall() {
    let chunks = floor_world();
    let mut player = flyer(Vec3::new(8.0, 40.0, 8.0));
    fly_for(&chunks, &mut player, 0.0, Vec3::ZERO, 0.5);
    player.set_flying(false, 0.0);
    fly_for(&chunks, &mut player, 0.0, Vec3::ZERO, 1.0);
    assert!(
        player.position.y < 35.0,
        "still at {} a second after flight ended",
        player.position.y
    );
}

/// Water does not get a say. A flying player in a lake is a flying
/// player; letting buoyancy have the vertical axis as well would be
/// two systems fighting over it.
#[test]
fn flight_beats_buoyancy() {
    let chunks = lake_world();
    let mut player = flyer(Vec3::new(8.0, 14.0, 8.0));
    fly_for(&chunks, &mut player, 0.0, Vec3::ZERO, 2.0);
    assert!(
        (player.position.y - 14.0).abs() < 0.2,
        "floated to {} instead of holding 14",
        player.position.y
    );
}

/// A speed that makes no sense leaves the old one alone rather than
/// producing a player who cannot move or one who crosses the world.
#[test]
fn a_nonsense_speed_is_ignored() {
    let mut player = Player::new((Vec3::ZERO).as_dvec3(), 5.5);
    player.set_flying(true, 20.0);
    assert_eq!(player.fly_speed, 20.0);
    player.set_flying(true, f32::NAN);
    assert_eq!(player.fly_speed, 20.0);
    player.set_flying(true, -3.0);
    assert_eq!(player.fly_speed, 20.0);
    player.set_flying(true, 10_000.0);
    assert_eq!(player.fly_speed, 80.0, "an absurd speed should clamp");
}

/// A stone floor at y = 0..=9.
pub fn floor_world() -> ChunkManager {
    world_of(|y| if y < 10 { BLOCK_STONE } else { BLOCK_AIR })
}

/// Nine chunks of the same column, so a test can walk.
///
/// **Not one chunk.** An unloaded chunk is a wall to the collider
/// now (see `for_each_solid`), so a one-chunk fixture is a room
/// eight metres from the middle in every direction -- and a test
/// that runs a player in a straight line for a second is testing
/// that wall rather than whatever it meant to test.
pub fn world_of(column: impl Fn(usize) -> primitive_shared::types::BlockId) -> ChunkManager {
    let mut cm = ChunkManager::new(4);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..primitive_shared::types::CHUNK_SIZE_Y {
        let id = column(y);
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, y, z)] = id;
            }
        }
    }
    for cx in -1..=1 {
        for cz in -1..=1 {
            cm.insert(Chunk {
                pos: ChunkPos::new(cx, cz),
                blocks: blocks.clone(),
            });
        }
    }
    cm
}

/// The stone floor of `floor_world`, with `block` put at (x, 10, z).
pub fn floor_with(x: i32, z: i32, block: primitive_shared::types::BlockId) -> ChunkManager {
    let mut chunks = floor_world();
    let mut chunk = chunks
        .get(primitive_shared::types::ChunkPos::new(0, 0))
        .unwrap()
        .clone();
    chunk.set(x as usize, 10, z as usize, block);
    chunks.insert(chunk);
    chunks
}

/// Where each piece of a palm's trunk went, and what it is.
type Trunk = Vec<((i32, i32, i32), primitive_shared::types::BlockId)>;

/// The generator's palm `variant` leaning `lean`, rooted on the stone
/// of `floor_world` at (4, 7): its trunk and nothing else, and where
/// each piece went.
fn palm_world(variant: u32, lean: (i32, i32)) -> (ChunkManager, Trunk) {
    use primitive_shared::types::{block_kind, BLOCK_PALM_TRUNK};
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    let trunk: Vec<_> = primitive_shared::worldgen::palm_cells(variant, lean)
        .into_iter()
        .filter(|(_, id)| block_kind(*id) == BLOCK_PALM_TRUNK)
        .map(|((dx, dy, dz), id)| ((4 + dx, 9 + dy, 7 + dz), id))
        .collect();
    for &((x, y, z), id) in &trunk {
        chunk.set(x as usize, y as usize, z as usize, id);
    }
    chunks.insert(chunk);
    (chunks, trunk)
}

#[test]
fn a_player_is_stopped_by_the_bark_of_a_leaning_palm_and_not_by_the_cells_it_grew_in() {
    // **"у пальмы поломаны коллизия она не соответствует модели".** Two
    // halves, both asked through `for_each_solid`, which every collision
    // the player has comes through. A collider standing wholly in the air
    // cell a trunk leans into meets the lean -- which it cannot, if the
    // cells round the region are not asked -- and a collider in the half
    // of a step's lower piece the bark has left meets nothing, where the
    // whole cell used to stop it.
    let (chunks, trunk) = palm_world(0, (1, 0));
    let palm_at = |x: i32, y: i32, z: i32| trunk.iter().any(|(c, _)| *c == (x, y, z));
    // A reference, so each neighbour closure borrows the world rather
    // than moving it out from under `for_each_solid` below.
    let world = &chunks;
    let near_of = |x: i32, y: i32, z: i32| {
        move |dx: i32, dy: i32, dz: i32| world.block_at(x + dx, y + dy, z + dz).unwrap_or(BLOCK_AIR)
    };
    // A slice leaning out through the +x face into a cell with no palm.
    let mut lean = None;
    for &((x, y, z), id) in &trunk {
        primitive_shared::geometry::for_each_block_box(id, x, y, z, near_of(x, y, z), |min, max| {
            if max[0] > (x + 1) as f32 + 0.05 && !palm_at(x + 1, y, z) {
                lean = Some((min, max));
            }
        });
    }
    let (lo, hi) = lean.expect("the palm never leans out of a piece into air");
    let cell = (hi[0].floor(), lo[1].floor(), lo[2].floor());
    let probe = (Vec3::new(cell.0 + 0.001, lo[1] + 0.01, cell.2 + 0.2), Vec3::new(cell.0 + 0.3, hi[1] - 0.01, cell.2 + 0.8));
    let overlaps = |bmin: [f32; 3], bmax: [f32; 3], (min, max): (Vec3, Vec3)| {
        (0..3).all(|a| bmin[a] < max[a] - CONTACT_SKIN && bmax[a] > min[a] + CONTACT_SKIN)
    };
    let mut met = false;
    for_each_solid(&chunks, probe.0, probe.1, |bmin, bmax| met |= overlaps(bmin, bmax, probe));
    assert!(met, "a collider in the cell beside the trunk walks through the lean at {lo:?}..{hi:?}");

    // The first step's lower piece, (4, 12, 7): its upper half on the
    // side away from the lean is air.
    assert!(palm_at(4, 12, 7) && palm_at(5, 12, 7), "the palm's first step moved");
    let empty = (Vec3::new(4.05, 12.55, 7.2), Vec3::new(4.5, 12.95, 7.8));
    let mut met = false;
    for_each_solid(&chunks, empty.0, empty.1, |bmin, bmax| met |= overlaps(bmin, bmax, empty));
    assert!(!met, "the half of a step the bark has left still stops a collider");
}

#[test]
fn walking_into_a_palm_trunk_from_any_side_never_lifts_a_player_more_than_a_step() {
    // "когда пытался залезть на пальму от 1 шага влез почти на верхушку
    // с огромной скоростью". Measured before the fix on variant 18 leaning
    // +x, walked into from the -x side: `try_step` fired on the quarter
    // slices nineteen times in twenty-two frames and stood the player 4.75
    // blocks up the bark. Palms of every height and both step patterns,
    // four leans, twenty-four headings each, walking and sprinting at the
    // root for four seconds: the feet never leave the sand by more than a
    // step -- and a step is only ever the floor here, so in practice not
    // at all.
    let mut worst = (0.0f32, String::new());
    for variant in [0u32, 1, 2, 3, 17, 18, 33, 50] {
        for lean in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let (chunks, _) = palm_world(variant, lean);
            for side in 0..24 {
                let angle = side as f32 / 24.0 * std::f32::consts::TAU;
                let root = Vec3::new(4.5, 10.0, 7.5);
                let start = root + Vec3::new(angle.cos(), 0.0, angle.sin()) * 2.5;
                let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
                for _ in 0..30 {
                    player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
                }
                for frame in 0..240 {
                    let toward = (root - player.position.as_vec3()).with_y(0.0).normalize_or_zero();
                    // Sprinting on alternate frames, so both speeds meet the bark.
                    player.update(&chunks, &[], toward, Vec3::X, false, false, frame % 2 == 0, 1.0 / 60.0);
                    let rose = player.position.y - 10.0;
                    if rose > f64::from(worst.0) {
                        worst = (rose as f32, format!("variant {variant} lean {lean:?} side {side} frame {frame} at {:?}", player.position));
                    }
                }
            }
        }
    }
    assert!(worst.0 <= PLAYER_STEP_HEIGHT + CONTACT_SKIN * 4.0, "rose {} : {}", worst.0, worst.1);
}

/// A stone floor with a column of one piece of branch standing on it at
/// (x, 10.., z), `height` pieces tall.
fn floor_with_a_column(x: usize, z: usize, height: usize, piece: primitive_shared::types::BlockId) -> ChunkManager {
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    for y in 10..10 + height {
        chunk.set(x, y, z, piece);
    }
    chunks.insert(chunk);
    chunks
}

/// Where a player walking along +x at `z` from x = 5.5 has got to after
/// two seconds.
fn walked_along_x(chunks: &ChunkManager, z: f32) -> f32 {
    let mut player = Player::new((Vec3::new(5.5, 10.0, z)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..120 {
        player.update(chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    player.position.x as f32
}

#[test]
fn a_player_walks_into_the_wood_of_a_tree_and_past_the_air_beside_it() {
    // **"добавь коллизию веткам".** A trunk eight sixteenths wide was a
    // whole cell of wall, and a sapling's stem was nothing at all. Each
    // walked at down its middle, and past the edge of its bark.
    use primitive_shared::types::branch;
    let bough = floor_with_a_column(8, 8, 3, branch(8));
    let stopped = walked_along_x(&bough, 8.5);
    let bark = 8.0 + 4.0 / 16.0 - PLAYER_HALF_WIDTH;
    assert!((stopped - bark).abs() < 0.01, "a trunk eight sixteenths wide stopped a player at x = {stopped}, and its bark is at {bark}");
    let beside = 8.0 + 12.0 / 16.0 + PLAYER_HALF_WIDTH + 0.02;
    assert!(walked_along_x(&bough, beside) > 10.0, "a player walking past a trunk was stopped by the air in its cell");

    let sapling = floor_with_a_column(8, 8, 2, branch(2));
    let stopped = walked_along_x(&sapling, 8.5);
    let bark = 8.0 + 7.0 / 16.0 - PLAYER_HALF_WIDTH;
    assert!((stopped - bark).abs() < 0.01, "a sapling's stem stopped a player at x = {stopped}, and its bark is at {bark}");
    let beside = 8.0 + 9.0 / 16.0 + PLAYER_HALF_WIDTH + 0.02;
    assert!(walked_along_x(&sapling, beside) > 10.0, "a player walking past a sapling was stopped by the air round its stem");
}

#[test]
fn a_player_walks_up_a_flight_of_steps_without_jumping() {
    // **"сделай ступеньки".** Three steps rising along +x, each put down
    // by someone walking up them (looking along +x is `Facing::West`,
    // the low side toward -x), with stone under the upper two. Every
    // rise is half a cell, which the step-up rides; asked through the
    // whole cell `block_box` gives, the first riser was a metre wall.
    use primitive_shared::types::{faced, Facing, BLOCK_TILE_ROOF};
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    let step = faced(BLOCK_TILE_ROOF, Facing::West);
    for (x, top) in [(8usize, 10usize), (9, 11), (10, 12)] {
        for y in 10..top {
            chunk.set(x, y, 8, BLOCK_STONE);
        }
        chunk.set(x, top, 8, step);
    }
    chunks.insert(chunk);
    let mut player = Player::new((Vec3::new(5.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    // The highest they got, since past the last step is a drop.
    let mut highest = player.position.y;
    for _ in 0..240 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
        highest = highest.max(player.position.y);
    }
    assert!(highest > 12.9, "a player walking at a flight of steps got no higher than {highest}, and is at {:?}", player.position);
}

/// **"Walking over steps puts the player on each level at once -- too
/// sharp."** The collider takes each half-block rise in one frame, as
/// it must; the view (`eye - view_step_lag`) has to rise over a tenth
/// of a second or so, and come down a flight the same way -- without
/// any jolt per frame bigger than walking on the flat would give, and
/// without being left behind once the player stops. Prints the
/// sequence, frame by frame, for the record.
#[test]
fn the_view_eases_up_and_down_a_flight_of_steps_while_the_feet_take_each_at_once() {
    use primitive_shared::types::{faced, Facing, BLOCK_TILE_ROOF};
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    let step = faced(BLOCK_TILE_ROOF, Facing::West);
    for (x, top) in [(8usize, 10usize), (9, 11), (10, 12)] {
        for y in 10..top {
            chunk.set(x, y, 8, BLOCK_STONE);
        }
        chunk.set(x, top, 8, step);
    }
    chunks.insert(chunk);
    let view = |p: &Player| p.eye_position().y as f32 - p.view_step_lag();
    let dt = 1.0 / 60.0;
    // Up: to the top, then stopped there.
    let mut player = Player::new(Vec3::new(6.5, 10.0, 8.5).as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut up = vec![(player.position.y as f32, view(&player))];
    for frame in 0..150 {
        let wish = if player.position.x < 10.4 { Vec3::X } else { Vec3::ZERO };
        player.update(&chunks, &[], wish, Vec3::X, false, false, false, dt);
        up.push((player.position.y as f32, view(&player)));
        if frame % 3 == 0 {
            eprintln!("up   {:5.3} s  feet {:6.3}  eye {:6.3}", frame as f32 * dt, up.last().unwrap().0, up.last().unwrap().1);
        }
    }
    // Down: off the top toward where they came from, and stopped.
    let mut down = vec![(player.position.y as f32, view(&player))];
    for frame in 0..150 {
        let wish = if player.position.x > 6.5 { -Vec3::X } else { Vec3::ZERO };
        player.update(&chunks, &[], wish, -Vec3::X, false, false, false, dt);
        down.push((player.position.y as f32, view(&player)));
        if frame % 3 == 0 {
            eprintln!("down {:5.3} s  feet {:6.3}  eye {:6.3}", frame as f32 * dt, down.last().unwrap().0, down.last().unwrap().1);
        }
    }
    let worst = |run: &[(f32, f32)], pick: fn(&(f32, f32)) -> f32| {
        run.windows(2).map(|w| (pick(&w[1]) - pick(&w[0])).abs()).fold(0.0f32, f32::max)
    };
    // How sharply the motion changes from one frame to the next: the
    // stop against a tread is a change of speed, not of place.
    let jolt = |run: &[(f32, f32)], pick: fn(&(f32, f32)) -> f32| {
        run.windows(3)
            .map(|w| ((pick(&w[2]) - pick(&w[1])) - (pick(&w[1]) - pick(&w[0]))).abs())
            .fold(0.0f32, f32::max)
    };
    let feet = |h: &(f32, f32)| h.0;
    let eye = |h: &(f32, f32)| h.1;
    let top = up.last().unwrap().0;
    assert!(top > 12.9, "the walk never reached the top of the flight: {top}");
    assert!(worst(&up, feet) > 0.45, "the collider no longer steps at once ({:.3})", worst(&up, feet));
    eprintln!(
        "up: feet jump {:.3} a frame, the view {:.3}; jolt feet {:.3}, view {:.3}",
        worst(&up, feet),
        worst(&up, eye),
        jolt(&up, feet),
        jolt(&up, eye)
    );
    eprintln!(
        "down: feet {:.3} a frame, the view {:.3}; jolt feet {:.3}, view {:.3}",
        worst(&down, feet),
        worst(&down, eye),
        jolt(&down, feet),
        jolt(&down, eye)
    );
    assert!(worst(&up, eye) < 0.13, "the view rose {:.3} in one frame going up", worst(&up, eye));
    // The constant-speed slide this replaced changed speed by 0.069 a
    // frame as it started and as it stopped.
    assert!(jolt(&up, eye) < 0.06, "the view's speed changed by {:.3} a frame going up", jolt(&up, eye));
    assert!(jolt(&down, eye) < jolt(&down, feet) * 0.7, "the view stops on a tread as hard as the feet do going down");
    // ...and it is not left behind: stopped, the view is the eye.
    for (run, name) in [(&up, "up"), (&down, "down")] {
        let (feet, eye) = *run.last().unwrap();
        assert!((eye - feet - EYE_HEIGHT).abs() < 1e-3, "stopped after going {name}, the view is {:.3} off the eye", eye - feet - EYE_HEIGHT);
    }
}

/// The eased trail is a spring that never overshoots: let go from a
/// whole step it closes within a twentieth of it in
/// `STEP_SMOOTHING_SECONDS`, never passes zero, and is done in a
/// third of a second whatever the frame rate.
#[test]
fn a_steps_trail_closes_within_the_smoothing_time_and_never_overshoots() {
    for fps in [20.0f32, 60.0, 144.0] {
        let mut ease = StepEase::default();
        ease.feet_moved(PLAYER_STEP_HEIGHT);
        let mut t = 0.0;
        let mut at_smoothing = None;
        while t < 0.35 {
            ease.settle(1.0 / fps);
            t += 1.0 / fps;
            assert!(ease.lag() >= 0.0, "the view went past the tread at {fps} fps");
            if at_smoothing.is_none() && t >= STEP_SMOOTHING_SECONDS - 1e-4 {
                at_smoothing = Some(ease.lag());
            }
        }
        let left = at_smoothing.unwrap();
        assert!(left < 0.06 * PLAYER_STEP_HEIGHT, "at {fps} fps {left:.3} of the step was left after {STEP_SMOOTHING_SECONDS} s");
        assert!(ease.lag() < 1e-3, "at {fps} fps the view never arrived");
    }
}

/// **A knock is a knock and not a flight**: the shove a blow hands the
/// body (`combat::KNOCKBACK`, and a boar's on a shield) carries it a
/// block or so, never as far as the server credits the anticheat for
/// (`combat::shove_carries`) -- past that, every fighter knocked back
/// while running would be corrected for speed. Standing, and running into
/// it the way it comes in a fight.
#[test]
fn a_knock_back_carries_no_further_than_the_server_credits() {
    use primitive_shared::combat;
    let boar = 6.0;
    for (shove, name) in [
        (Vec3::new(combat::KNOCKBACK, combat::KNOCKBACK_LIFT, 0.0), "a blow"),
        (Vec3::new(boar, boar * 0.35, 0.0), "a boar's charge"),
    ] {
        let chunks = floor_world();
        let mut player = Player::new((Vec3::new(0.5, 10.0, 0.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..30 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        let start = player.position;
        player.velocity += shove;
        for _ in 0..180 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        let carried = (player.position - start).with_y(0.0).length() as f32;
        let credited = combat::shove_carries(shove.to_array());
        assert!(carried > 0.6, "{name} moved the body only {carried:.2} blocks");
        assert!(
            carried + 0.25 < credited,
            "{name} carried the body {carried:.2} blocks and the server credits {credited:.2}"
        );
    }
}

/// A stone floor with one step of `kind` facing `facing` on it at
/// (8, 10, 8), and nothing under it or behind it.
fn floor_with_a_step(kind: primitive_shared::types::BlockId, facing: primitive_shared::types::Facing) -> ChunkManager {
    let mut chunks = floor_world();
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    chunk.set(8, 10, 8, primitive_shared::types::faced(kind, facing));
    chunks.insert(chunk);
    chunks
}

/// Walks a player from `start` along `heading` for `seconds`, and
/// returns every height their feet stood at after each frame.
fn heights_walking(chunks: &ChunkManager, start: Vec3, heading: Vec3, seconds: f32) -> Vec<f32> {
    let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
    (0..(seconds * 60.0) as usize)
        .map(|_| {
            player.update(chunks, &[], heading, heading, false, false, false, 1.0 / 60.0);
            player.position.y as f32
        })
        .collect()
}

const EVERY_STEP: [primitive_shared::types::BlockId; 5] = [
    primitive_shared::types::BLOCK_PLANK_STAIRS,
    primitive_shared::types::BLOCK_COBBLESTONE_STAIRS,
    primitive_shared::types::BLOCK_TILE_ROOF,
    primitive_shared::types::BLOCK_THATCH_ROOF,
    primitive_shared::types::BLOCK_BRANCH_ROOF,
];

#[test]
fn a_step_is_aimed_at_the_tread_and_the_riser_it_is_drawn_with_not_the_air_over_the_tread() {
    // **"у ступенек странная коллизия".** The ray used to stop at the
    // box round the step, the whole cell, so looking down at a tread
    // from in front of the step it came in through the cell's front face
    // over the tread -- and a block put on the tread went into the cell
    // in front of the step, on the ground. Asked of every kind and
    // facing from a standing eye two cells in front: the tread's top
    // puts a block on the step, the riser's face puts one in front of it.
    use primitive_shared::types::{faced, Facing};
    use primitive_shared::geometry::STEP_TREAD;
    for kind in EVERY_STEP {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let chunks = floor_with_a_step(kind, facing);
            assert_eq!(chunks.block_at(8, 10, 8), Some(faced(kind, facing)));
            let (fx, fz) = facing.step();
            let front = Vec3::new(fx as f32, 0.0, fz as f32);
            let middle = Vec3::new(8.5, 10.0, 8.5);
            let eye = middle + front * 2.0 + Vec3::Y * 1.62;
            // The middle of what shows of the tread, and of the riser's face.
            let tread = middle + front * (0.5 - STEP_TREAD * 0.5) + Vec3::Y * 0.5;
            let riser = middle + front * (0.5 - STEP_TREAD) + Vec3::Y * 0.75;
            for (target, wanted, what) in [
                (tread, (8, 11, 8), "the tread"),
                (riser, (8 + fx, 10, 8 + fz), "the riser"),
            ] {
                let hit = raycast_block(&chunks, eye.as_dvec3(), (target - eye).normalize(), 5.0);
                assert_eq!(
                    hit,
                    Some(((8, 10, 8), wanted)),
                    "{kind} {facing:?}: a click at {what} lands a block at {hit:?}"
                );
            }
        }
    }
}

#[test]
fn walking_at_a_step_from_its_low_side_stands_on_the_tread_before_the_riser() {
    // **"ступеньки сломаны у них нету ступени и меня сразу поднимает как
    // подхожу к ним".** Measured before the fix: the frame that stepped a
    // player onto the tread (feet at 10.5) also stood them on the riser
    // (11.0) -- a whole block in one frame, the tread never stood on.
    // `settle_onto_step` took every box in the cells the collider spans
    // as something it was standing in, and the riser shares the tread's
    // cell; it lifted onto a box five sixteenths behind the body.
    use primitive_shared::types::Facing;
    for kind in EVERY_STEP {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let chunks = floor_with_a_step(kind, facing);
            // From three cells out on the low side, which is the side
            // `Facing::step` points at, straight at the middle.
            let (sx, sz) = facing.step();
            let middle = Vec3::new(8.5, 10.0, 8.5);
            let start = middle + Vec3::new(sx as f32, 0.0, sz as f32) * 3.0;
            let heading = (middle - start).normalize();
            let heights = heights_walking(&chunks, start, heading, 2.0);
            let mut last = 10.0f32;
            for (frame, &y) in heights.iter().enumerate() {
                assert!(
                    y - last <= PLAYER_STEP_HEIGHT + CONTACT_SKIN * 4.0,
                    "{kind} {facing:?}: frame {frame} rose {} in one frame, from {last} to {y}",
                    y - last
                );
                last = y;
            }
            let on_tread = heights.iter().filter(|&&y| (y - 10.5).abs() < 0.01).count();
            assert!(on_tread >= 3, "{kind} {facing:?}: stood on the tread for {on_tread} frames: {heights:?}");
            assert!(
                heights.iter().any(|&y| (y - 11.0).abs() < 0.01),
                "{kind} {facing:?}: never got onto the riser: {heights:?}"
            );
        }
    }
}

#[test]
fn a_player_who_stops_on_the_tread_of_a_step_stays_on_the_tread() {
    // The other half of the same report: the lower half of a step is a
    // place to stand (`geometry::STEP_TREAD`), and with the riser lifting
    // anybody in its cell it was not -- stopping there stood the player
    // on the upper half the next frame.
    use primitive_shared::types::{Facing, BLOCK_PLANK_STAIRS};
    let chunks = floor_with_a_step(BLOCK_PLANK_STAIRS, Facing::North);
    // The low side of a north-facing step is -z: stand the player on the
    // tread with their toes a hair short of the riser -- the heel over
    // the front edge, as a body stands on any stair.
    use primitive_shared::geometry::STEP_TREAD;
    let toes = 8.0 + STEP_TREAD - 0.01;
    let mut player = Player::new(Vec3::new(8.5, 10.5, toes - PLAYER_HALF_WIDTH).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..60 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::Z, false, false, false, 1.0 / 60.0);
    }
    assert!((player.position.y - 10.5).abs() < 0.01, "a player standing on the tread ended at {:?}", player.position);
}

#[test]
fn nothing_two_blocks_tall_is_climbed_by_jumping_at_it_from_the_ground() {
    // **"могу взбираться на любые не полные блоки, в том числе на
    // сушилку, за 1 прыжок".** Before the fix `settle_onto_step` stood a
    // jumper on any box in the cells their body spanned, touched or not,
    // once its top was within a step of their feet -- and a jump's apex is
    // within a step of two blocks. A drying rack (two by two), two upright
    // stakes one on the other, and a chest on a chest; run at from sixteen
    // headings, jumping on every other frame for three seconds. The feet
    // never get higher than a jump carries them.
    use primitive_shared::types::{faced, rack_cells, Facing, BLOCK_CHEST, BLOCK_STAKE, STAKE_UPRIGHT};
    let stake = BLOCK_STAKE | STAKE_UPRIGHT;
    type Cells = Vec<((i32, i32, i32), primitive_shared::types::BlockId)>;
    let tall: [(&str, Cells); 3] = [
        ("a drying rack", rack_cells((8, 10, 8), Facing::North).to_vec()),
        ("two stakes", vec![((8, 10, 8), stake), ((8, 11, 8), stake)]),
        ("two chests", vec![((8, 10, 8), faced(BLOCK_CHEST, Facing::North)), ((8, 11, 8), faced(BLOCK_CHEST, Facing::North))]),
    ];
    for (name, cells) in tall {
        let mut chunks = floor_world();
        let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
        for &((x, y, z), id) in &cells {
            chunk.set(x as usize, y as usize, z as usize, id);
        }
        chunks.insert(chunk);
        let middle = Vec3::new(8.5, 10.0, 8.5);
        for side in 0..16 {
            let angle = side as f32 / 16.0 * std::f32::consts::TAU;
            let start = middle + Vec3::new(angle.cos(), 0.0, angle.sin()) * 2.5;
            let heading = (middle - start).normalize();
            let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
            let mut highest = 10.0f64;
            for frame in 0..180 {
                let jump = frame % 2 == 0;
                player.update(&chunks, &[], heading, heading, jump, jump, false, 1.0 / 60.0);
                highest = highest.max(player.position.y);
            }
            assert!(highest < 11.6, "{name}, heading {side}: a jump from the ground got the feet to {highest}, and they ended at {:?}", player.position);
        }
    }
}

#[test]
fn walking_at_a_step_from_any_side_never_climbs_more_than_a_half_block_at_once() {
    // From the flanks the tread is a half-block kerb and the riser a
    // metre wall; from the back the whole cell is a wall. Every heading
    // round the step, at the tread's middle and at the riser's: no frame
    // lifts the player more than a step, and nothing but the tread and
    // the riser is ever stood on.
    use primitive_shared::types::Facing;
    for kind in EVERY_STEP {
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let chunks = floor_with_a_step(kind, facing);
            for side in 0..16 {
                let angle = side as f32 / 16.0 * std::f32::consts::TAU;
                let middle = Vec3::new(8.5, 10.0, 8.5);
                let start = middle + Vec3::new(angle.cos(), 0.0, angle.sin()) * 2.5;
                let heading = (middle - start).normalize();
                let heights = heights_walking(&chunks, start, heading, 1.5);
                let mut last = 10.0f32;
                for &y in &heights {
                    assert!(
                        y - last <= PLAYER_STEP_HEIGHT + CONTACT_SKIN * 4.0,
                        "{kind} {facing:?} from heading {side}: rose from {last} to {y} in one frame"
                    );
                    let resting = [10.0, 10.5, 11.0].iter().any(|h| (y - h).abs() < 0.02);
                    assert!(resting || y < last, "{kind} {facing:?} from heading {side}: stood at {y}");
                    last = y;
                }
            }
        }
    }
}

#[test]
fn walking_into_a_tree_from_any_side_never_lifts_a_player_more_than_a_step() {
    // The palm's ratchet (`for_each_solid_tagged`), asked of the wood of
    // every other tree, which is not tagged as bark: its tops at one
    // height lie within seven sixteenths of each other and the next height
    // is a cell on, so no run of steps climbs it. The generator's
    // saplings, young trees and grown trees, walked at from sixteen
    // headings, walking and sprinting, for three seconds each.
    use primitive_shared::types::{is_branch, BLOCK_LEAVES};
    let mut worst = (0.0f32, String::new());
    for stage in 0..primitive_shared::worldgen::TREE_STAGES {
        for variant in [0u32, 3, 7, 40] {
            let mut chunks = floor_world();
            let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
            let cells = primitive_shared::worldgen::tree_stage_cells(stage, variant, BLOCK_LEAVES, |_, _| 0).expect("a stage");
            for ((dx, dy, dz), id) in cells {
                let (x, y, z) = (8 + dx, 9 + dy, 8 + dz);
                if is_branch(id) && (0..16).contains(&x) && (0..16).contains(&z) {
                    chunk.set(x as usize, y as usize, z as usize, id);
                }
            }
            chunks.insert(chunk);
            for side in 0..16 {
                let angle = side as f32 / 16.0 * std::f32::consts::TAU;
                let root = Vec3::new(8.5, 10.0, 8.5);
                let mut player = Player::new((root + Vec3::new(angle.cos(), 0.0, angle.sin()) * 2.5).as_dvec3(), DEFAULT_MOVE_SPEED);
                for frame in 0..180 {
                    let toward = (root - player.position.as_vec3()).with_y(0.0).normalize_or_zero();
                    player.update(&chunks, &[], toward, Vec3::X, false, false, frame % 2 == 0, 1.0 / 60.0);
                    let rose = player.position.y - 10.0;
                    if rose > f64::from(worst.0) {
                        worst = (rose as f32, format!("stage {stage} tree {variant:#x} side {side} frame {frame} at {:?}", player.position));
                    }
                }
            }
        }
    }
    assert!(worst.0 <= PLAYER_STEP_HEIGHT + CONTACT_SKIN * 4.0, "rose {} : {}", worst.0, worst.1);
}

/// **What looking a ring of columns further costs**, against the scan it
/// replaced, in the same binary on the same fixture.
///
/// ```text
/// cargo test --release -p primitive_client --lib \
///     what_the_palm_ring_costs_the_collider -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement: run in release"]
fn what_the_palm_ring_costs_the_collider() {
    let chunks = floor_world();
    let (min, max) = player_box(Vec3::new(8.5, 10.0, 8.5), UPRIGHT);
    // The scan as it was: the cells the region spans and their boxes.
    let narrow = |visit: &mut dyn FnMut([f32; 3], [f32; 3])| {
        let (x0, x1) = (min.x.floor() as i32, (max.x - CONTACT_SKIN).floor() as i32);
        let (y0, y1) = (min.y.floor() as i32, (max.y - CONTACT_SKIN).floor() as i32);
        let (z0, z1) = (min.z.floor() as i32, (max.z - CONTACT_SKIN).floor() as i32);
        for bz in z0..=z1 {
            for bx in x0..=x1 {
                let Some(column) = chunks.column(bx, bz) else { continue };
                for by in y0..=y1 {
                    if let Some((bmin, bmax)) = primitive_shared::geometry::block_box(column.block(by), bx, by, bz) {
                        visit(bmin, bmax);
                    }
                }
            }
        }
    };
    const CALLS: u32 = 2_000_000;
    let mut sink = 0usize;
    let started = std::time::Instant::now();
    for _ in 0..CALLS {
        narrow(&mut |_, _| sink += 1);
    }
    let before = started.elapsed().as_secs_f64() * 1e9 / CALLS as f64;
    let started = std::time::Instant::now();
    for _ in 0..CALLS {
        for_each_solid(&chunks, min, max, |_, _| sink += 1);
    }
    let after = started.elapsed().as_secs_f64() * 1e9 / CALLS as f64;
    println!("for_each_solid on open floor: {before:.1} ns a call before the ring, {after:.1} ns with it ({sink} boxes)");
}

/// A floor of ice at y = 0..=9, so the whole fixture is a rink.
fn ice_world() -> ChunkManager {
    world_of(|y| {
        if y < 10 {
            primitive_shared::types::BLOCK_ICE
        } else {
            BLOCK_AIR
        }
    })
}

/// Runs a player forward for `seconds`, then lets go of the keys for
/// `coast` seconds, and answers how far they travelled after letting
/// go.
fn coast_distance(chunks: &ChunkManager, seconds: f32, coast: f32) -> f32 {
    coast_distance_at(chunks, seconds, coast, 1.0 / 60.0)
}

/// The same, at a chosen frame time -- which is the point of
/// `letting_go_stops_you_in_the_same_distance_at_every_frame_rate`.
fn coast_distance_at(chunks: &ChunkManager, seconds: f32, coast: f32, dt: f32) -> f32 {
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..(seconds / dt) as usize {
        player.update(chunks, &[], Vec3::X, Vec3::X, false, false, false, dt);
    }
    let from = player.position.x;
    for _ in 0..(coast / dt) as usize {
        player.update(chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, dt);
    }
    (player.position.x - from) as f32
}

#[test]
fn letting_go_bleeds_the_same_speed_away_at_every_frame_rate() {
    // **A frame rate is not a difficulty setting.** Friction was
    // integrated to first order -- `v * (1 - friction * dt)` -- so
    // how much of a walk survived a tenth of a second of letting go
    // depended on how the frames fell inside it: 0.88 blocks a
    // second at twenty frames, 1.44 at sixty, 1.65 on a machine fast
    // enough not to need `PHYSICS_STEP` at all, against a true
    // answer of 1.656. Nearly twice the speed retained, decided by
    // the machine -- and the wrong way round, so a stuttering
    // computer also handled twitchier.
    //
    // Twenty is in the list on purpose even though `PHYSICS_STEP`
    // keeps the shipped game at a sixtieth: this is the collider's
    // own property, and the substepping in `lib.rs` is a second
    // guard rather than the reason there is one.
    let chunks = floor_world();
    let remaining = |dt: f32| {
        let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..(2.0 / dt) as usize {
            player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, dt);
        }
        for _ in 0..(0.1 / dt).round() as usize {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, dt);
        }
        player.horizontal_speed()
    };
    // Frame rates that divide the tenth of a second exactly: a step
    // that has to be rounded to fit would be comparing a slightly
    // different length of coast, which is a measurement error
    // dressed up as a failure.
    let reference = remaining(1.0 / 60.0);
    for hz in [20.0f32, 30.0, 100.0, 200.0, 300.0, 2000.0] {
        let speed = remaining(1.0 / hz);
        assert!(
            (speed - reference).abs() < 0.01,
            "a tenth of a second of letting go left {speed} b/s at {hz} frames a second, \
             against {reference} at sixty"
        );
    }
}

#[test]
fn letting_go_stops_you_in_much_the_same_distance_at_every_frame_rate() {
    // The half of the same number a player actually sees, and the
    // reason the tolerance here is a whole five centimetres rather
    // than the millimetre above.
    //
    // Friction is exact now; the *position* is still advanced by the
    // velocity at the end of a step rather than by the integral
    // across it, so a slide still comes out a little short and how
    // short depends on `dt`. Across the frame times the game can
    // actually produce -- `PHYSICS_STEP` caps a step at a sixtieth
    // of a second -- that residual is 0.41 blocks against a true
    // 0.46, and it used to be 0.37 against 0.46. It was left there
    // deliberately: making the horizontal integration exact as well
    // means the acceleration, the friction and the drag of water all
    // have to agree about what a step means, and half a centimetre
    // of slide is not worth reopening water for. This test is what
    // stops it getting worse again.
    let chunks = floor_world();
    let reference = coast_distance_at(&chunks, 2.0, 2.0, 1.0 / 60.0);
    for hz in [60.0f32, 144.0, 300.0, 2000.0] {
        let coast = coast_distance_at(&chunks, 2.0, 2.0, 1.0 / hz);
        assert!(
            (coast - reference).abs() < 0.05,
            "at {hz} frames a second a player slid {coast} blocks after letting go, \
             against {reference} at sixty"
        );
    }
}

#[test]
fn one_long_frame_does_not_stop_a_sprinter_dead() {
    // The far end of the same bug. `1 - friction * dt` goes negative
    // once a step is longer than `1 / friction`, and it was clamped
    // to zero -- so on stone (friction 12) any frame longer than a
    // twelfth of a second took *all* of a player's speed, at once.
    // The collider's own solidity tests run frames of a tenth of a
    // second on purpose, which is over that cliff.
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    player.velocity = Vec3::new(DEFAULT_MOVE_SPEED, 0.0, 0.0);
    player.apply_friction(GROUND_FRICTION, 0.25);
    // Three seconds' worth of friction in one step still leaves
    // something; what it must not leave is nothing.
    assert!(
        player.horizontal_speed() > 0.0,
        "one long frame took every last bit of a sprint"
    );

    // ...and the bite is the same however the frames fall, which is
    // the property the exponential is there for.
    let mut long = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    long.velocity = Vec3::new(DEFAULT_MOVE_SPEED, 0.0, 0.0);
    long.apply_friction(GROUND_FRICTION, 0.1);
    let mut short = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    short.velocity = Vec3::new(DEFAULT_MOVE_SPEED, 0.0, 0.0);
    for _ in 0..20 {
        short.apply_friction(GROUND_FRICTION, 0.005);
    }
    assert!(
        (long.horizontal_speed() - short.horizontal_speed()).abs() < 1e-3,
        "one tenth-of-a-second frame left {} and twenty short ones left {}",
        long.horizontal_speed(),
        short.horizontal_speed()
    );
}

/// The highest the feet get, and how long they are off the ground,
/// for a standing jump taken at `dt` per step.
fn standing_jump(chunks: &ChunkManager, dt: f32) -> (f32, f32) {
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    // One settling step, so the jump is taken from the ground
    // rather than from wherever `new` put the feet.
    player.update(chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, dt);
    let floor = player.position.y;
    player.update(chunks, &[], Vec3::ZERO, Vec3::X, true, true, false, dt);
    let mut apex = player.position.y;
    let mut airtime = dt;
    for _ in 0..10_000 {
        player.update(chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, dt);
        apex = apex.max(player.position.y);
        if player.grounded {
            break;
        }
        airtime += dt;
    }
    ((apex - floor) as f32, airtime)
}

#[test]
fn a_jump_reaches_the_same_height_at_every_frame_rate() {
    // **The same key must do the same thing on every machine.** The
    // position used to be advanced by the velocity gravity had
    // *already* been applied to, which charges a whole step of
    // falling to a body that only fell for part of it. What came out
    // was a jump that measured 1.32 blocks at thirty frames a
    // second, 1.39 at sixty and 1.45 at a thousand -- a tenth of a
    // block of jump handed out for owning a better computer, with
    // the airtime, and therefore the length of a running jump,
    // stretching with it.
    //
    // The tolerance is a centimetre because that is all that is
    // left: the trajectory is exact now, so the only spread is where
    // a sample lands relative to the true apex.
    let chunks = floor_world();
    let (height, airtime) = standing_jump(&chunks, 1.0 / 60.0);
    for hz in [20.0f32, 30.0, 120.0, 144.0, 300.0, 1000.0] {
        let (h, t) = standing_jump(&chunks, 1.0 / hz);
        assert!(
            (h - height).abs() < 0.01,
            "a jump at {hz} frames a second reached {h} against {height} at sixty"
        );
        assert!(
            (t - airtime).abs() < 0.05,
            "a jump at {hz} frames a second lasted {t}s against {airtime}s at sixty"
        );
    }
}

#[test]
fn a_running_jump_covers_the_same_ground_at_every_frame_rate() {
    // The half of the same bug a player would actually notice: a gap
    // you can clear is a gap you can clear. Airtime followed the
    // frame rate, so the distance did too -- 6.31 blocks at sixty
    // against 6.40 at a thousand.
    let chunks = floor_world();
    let jump_length = |dt: f32| {
        let mut player = Player::new((Vec3::new(2.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..(1.0 / dt) as usize {
            player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, true, dt);
        }
        let from = player.position.x;
        player.update(&chunks, &[], Vec3::X, Vec3::X, true, true, true, dt);
        for _ in 0..10_000 {
            player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, true, dt);
            if player.grounded {
                break;
            }
        }
        player.position.x - from
    };
    let reference = jump_length(1.0 / 60.0);
    for hz in [30.0f32, 144.0, 300.0, 1000.0] {
        let distance = jump_length(1.0 / hz);
        assert!(
            (distance - reference).abs() < 0.1,
            "a running jump at {hz} frames a second carried {distance} blocks \
             against {reference} at sixty"
        );
    }
}

#[test]
fn a_player_carries_further_on_ice_than_on_stone() {
    // The whole of what grip is for. Same walk, same release, and
    // the only difference is what is under the feet.
    let on_stone = coast_distance(&floor_world(), 2.0, 1.5);
    let on_ice = coast_distance(&ice_world(), 2.0, 1.5);
    assert!(
        on_stone < 0.6,
        "stone let a player coast {on_stone} blocks after letting go"
    );
    assert!(
        on_ice > on_stone * 4.0,
        "ice ({on_ice}) is barely different from stone ({on_stone})"
    );
}

#[test]
fn ice_does_not_make_a_player_faster() {
    // Grip stretches the time either side of top speed; it must not
    // change the top speed itself, or a frozen lake becomes a
    // shortcut and the server's anti-cheat starts arguing with a
    // client that is doing nothing wrong.
    let chunks = ice_world();
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let dt = 1.0 / 60.0;
    for _ in 0..600 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, dt);
    }
    assert!(
        player.horizontal_speed() <= DEFAULT_MOVE_SPEED + 0.01,
        "ice ran a player up to {}",
        player.horizontal_speed()
    );
}

#[test]
fn ice_is_slower_to_get_going_than_stone() {
    // The other half of the same number, and the half that stops
    // "slippery" being a free head start: the first stride on ice
    // has to be worse than the first stride on stone.
    let sprint = |chunks: &ChunkManager| {
        let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..12 {
            player.update(chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        player.horizontal_speed()
    };
    assert!(
        sprint(&ice_world()) < sprint(&floor_world()) * 0.5,
        "the first fifth of a second on ice was not slower than on stone"
    );
}

#[test]
fn a_player_falls_and_lands_on_the_floor() {
    let chunks = floor_world();
    let mut player = Player::new((Vec3::new(8.0, 25.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..400 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(player.grounded, "player never landed");
    assert!(
        (player.position.y - 10.0).abs() < 0.1,
        "landed at {} instead of on top of the floor",
        player.position.y
    );
}

/// Every block a player can stand on that does not fill its cell,
/// with the height its top sits at.
///
/// **Read off the block table rather than written out here.** The
/// bug this list exists for was a property of the *shape*, not of
/// the campfire, and a list typed by hand would have to be
/// remembered on the day a fourth short block is added -- which is
/// exactly the day it would not be. Three today: a campfire, lit or
/// not, at a quarter of a cell, and a dropped pack at half of one.
///
/// Shared with `anticheat_agreement_tests`, which asks the other
/// half of the same question: the collider here decides where these
/// blocks put a player, and the server has to be able to explain
/// the answer.
pub(crate) fn part_height_blocks() -> Vec<(primitive_shared::types::BlockId, &'static str, f32)>
{
    let found: Vec<_> = primitive_shared::blocks::BLOCKS
        .iter()
        .map(|def| {
            (def.id, def.name, primitive_shared::types::collision_height(def.id))
        })
        .filter(|&(_, _, height)| height > 0.0 && height < 1.0)
        .collect();
    assert!(
        !found.is_empty(),
        "nothing in the block table is shorter than its cell any more, \
         so these tests are checking nothing"
    );
    found
}

#[test]
fn a_block_that_does_not_fill_its_cell_is_still_jumped_off() {
    // **"Прыжок на костре или рюкзаке не работает."** Standing on
    // anything shorter than its cell, the jump key did nothing at
    // all -- not a short hop, nothing. See the note in `sweep_axis`
    // about a box the collider has already gone past.
    for (block, name, height) in part_height_blocks() {
        let chunks = floor_with(8, 8, block);
        let mut player = Player::new((Vec3::new(8.5, 11.5, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..60 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        }
        let rest = player.position.y;
        assert!(
            (rest - f64::from(10.0 + height)).abs() < 0.05,
            "a player dropped onto a {name} settled at {rest} rather than {}",
            10.0 + height
        );
        assert!(player.grounded, "standing on a {name} did not read as ground");

        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, true, true, false, 1.0 / 60.0);
        assert!(player.jumped, "the jump key on a {name} did nothing");
        let mut apex = player.position.y;
        for _ in 0..120 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
            apex = apex.max(player.position.y);
        }
        assert!(
            apex - rest > 1.0,
            "a jump off a {name} rose {:.2} blocks, which is not a jump",
            apex - rest
        );
    }
}

#[test]
fn a_fall_that_outruns_a_frame_still_stops_at_the_floor() {
    // **The classic collision failure, pinned at the collider rather
    // than at its caller.** The frame loop steps physics in fixed
    // slices (`PHYSICS_STEP` in `lib.rs`), so a stutter cannot hand
    // this a huge `dt` today -- and this game does stutter while
    // terrain streams. That substepping is one guard; the sweep is
    // the other, and it is the one a refactor could quietly lose.
    //
    // At terminal velocity a half-second step is twenty-five blocks
    // of travel against a floor one block thick. A collider that
    // tested where the player *ends up* rather than where they went
    // would find air on both sides of the floor and drop them out of
    // the world.
    let chunks = world_of(|y| if y == 9 { BLOCK_STONE } else { BLOCK_AIR });
    let mut player = Player::new((Vec3::new(8.0, 40.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..20 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 0.5);
    }
    assert!(
        (player.position.y - 10.0).abs() < 0.1,
        "fell through a one-block floor: ended at {}",
        player.position.y
    );
    assert!(player.grounded, "landed but did not notice");
}

#[test]
fn move_speed_from_settings_is_actually_used() {
    let chunks = floor_world();
    let mut slow = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), 1.0);
    let mut fast = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), 8.0);
    for _ in 0..30 {
        slow.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
        fast.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(
        fast.position.x > slow.position.x + 0.5,
        "the configured speed had no effect"
    );
}

#[test]
fn players_cannot_stand_inside_each_other() {
    let chunks = floor_world();
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let other = Vec3::new(8.6, 10.0, 8.0);
    for _ in 0..60 {
        player.update(&chunks, &[other.as_dvec3()], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(
        !aabb_overlaps_player(player.position.as_vec3(), UPRIGHT, other),
        "walked straight through another player"
    );
}

/// Jumps, then holds a direction for `frames` while airborne.
///
/// The launch frame is deliberately steered with nothing at all. It
/// is still a *grounded* frame, so any input on it accelerates at
/// ground rates and would be counted as air control by whatever the
/// test measures afterwards.
fn jump_then_steer(chunks: &ChunkManager, player: &mut Player, dir: Vec3, frames: usize) {
    player.update(chunks, &[], Vec3::ZERO, Vec3::X, true, false, false, 1.0 / 60.0);
    for _ in 0..frames {
        player.update(chunks, &[], dir, Vec3::X, false, false, true, 1.0 / 60.0);
    }
}

/// Brings the player up to steady speed on flat ground.
fn run_up(chunks: &ChunkManager, player: &mut Player, dir: Vec3, sprinting: bool) {
    for _ in 0..60 {
        player.update(chunks, &[], dir, Vec3::X, false, false, sprinting, 1.0 / 60.0);
    }
}

#[test]
fn you_cannot_speed_up_in_mid_air() {
    // The whole point of the air cap. Jump while sprinting and hold
    // forward: you keep what you had and gain nothing.
    let chunks = floor_world();
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    run_up(&chunks, &mut player, Vec3::X, true);
    let ground_speed = player.horizontal_speed();
    assert!(ground_speed > DEFAULT_MOVE_SPEED, "never reached a sprint");

    jump_then_steer(&chunks, &mut player, Vec3::X, 20);
    assert!(!player.grounded, "should still be airborne");
    assert!(
        player.horizontal_speed() <= ground_speed + 0.01,
        "gained speed in the air: {} then {}",
        ground_speed,
        player.horizontal_speed()
    );
}

#[test]
fn you_can_still_steer_a_little_in_mid_air() {
    // Capped is not frozen: a jump with no control at all feels
    // broken in the other direction.
    let chunks = floor_world();
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    run_up(&chunks, &mut player, Vec3::X, false);
    jump_then_steer(&chunks, &mut player, Vec3::Z, 20);
    assert!(
        player.velocity.z > 0.2,
        "no air steering at all: z velocity {}",
        player.velocity.z
    );
    assert!(
        player.velocity.z <= AIR_CONTROL_SPEED + 0.01,
        "air steering ran past its cap: {}",
        player.velocity.z
    );
}

#[test]
fn a_standing_jump_does_not_become_a_sprint() {
    // Jumping from a standstill and holding forward must not build
    // up to walking speed in the air.
    let chunks = floor_world();
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    jump_then_steer(&chunks, &mut player, Vec3::X, 25);
    assert!(
        player.horizontal_speed() <= AIR_CONTROL_SPEED + 0.01,
        "a standing jump reached {} blocks per second",
        player.horizontal_speed()
    );
}

#[test]
fn a_jump_keeps_the_run_that_launched_it() {
    // The other half: momentum survives leaving the ground, so a
    // running jump goes further than a standing one.
    let chunks = floor_world();
    let launch = |sprinting: bool| {
        let mut player = Player::new((Vec3::new(2.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
        run_up(&chunks, &mut player, Vec3::X, sprinting);
        let start = player.position.x;
        jump_then_steer(&chunks, &mut player, Vec3::X, 30);
        player.position.x - start
    };
    assert!(
        launch(true) > launch(false),
        "a sprinting jump covered no more ground than a walking one"
    );
}

#[test]
fn letting_go_slows_you_down_instead_of_stopping_you_dead() {
    let chunks = floor_world();
    let mut player = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..60 {
        player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    let moving = player.horizontal_speed();
    player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    let after_one_frame = player.horizontal_speed();
    assert!(after_one_frame < moving, "friction did nothing");
    assert!(after_one_frame > 0.0, "stopped dead in a single frame");

    for _ in 0..60 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(
        player.horizontal_speed() < 0.05,
        "never came to rest: {}",
        player.horizontal_speed()
    );
}

#[test]
fn a_walker_builds_speed_over_the_first_step_at_every_frame_rate() {
    let chunks = floor_world();
    for hz in [30, 60, 120] {
        let mut player = Player::new(Vec3::new(8.0, 10.0, 8.0).as_dvec3(), DEFAULT_MOVE_SPEED);
        player.grounded = true;
        for frame in 1..=hz / 2 {
            player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, false, 1.0 / hz as f32);
            if frame == hz / 5 {
                assert!((0.44..0.56).contains(&(player.horizontal_speed() / DEFAULT_MOVE_SPEED)));
            }
        }
        assert!((player.horizontal_speed() - DEFAULT_MOVE_SPEED).abs() < 0.01);
    }
}

#[test]
fn teleport_clears_momentum() {
    let mut player = Player::new((Vec3::new(0.0, 50.0, 0.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    player.velocity = Vec3::new(3.0, -20.0, 1.0);
    player.teleport((Vec3::new(1.0, 2.0, 3.0)).as_dvec3());
    assert_eq!(player.position, (Vec3::new(1.0, 2.0, 3.0)).as_dvec3());
    assert_eq!(player.velocity, Vec3::ZERO);
}

#[test]
fn somebody_walking_into_you_shoves_you_out_instead_of_welding_you() {
    // A remote player's box is carried by the network, not by this
    // collider, so it walks straight through anyone standing still.
    // Whoever it landed on was then blocked on every axis at once
    // by the very box they were inside: unable to walk, unable to
    // fall, stuck in mid-air until the other player wandered off.
    let chunks = floor_world();
    let mut player = Player::new((Vec3::new(8.5, 10.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
    let other = Vec3::new(8.5, 10.0, 8.5); // standing exactly on them
    player.update(&chunks, &[other.as_dvec3()], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    assert!(
        !aabb_overlaps_player(player.position.as_vec3(), UPRIGHT, other),
        "left standing inside another player at {:?}",
        player.position
    );
    // Pushed aside, not dropped through the floor or launched.
    assert!(
        (player.position.y - 10.0).abs() < 0.05,
        "left the floor while getting out of the way, y={}",
        player.position.y
    );

    // ...and once out, they can walk again.
    let before = player.position.x;
    for _ in 0..30 {
        player.update(&chunks, &[other.as_dvec3()], Vec3::X, Vec3::X, false, false, false, 1.0 / 60.0);
    }
    assert!(
        player.position.x > before + 0.5,
        "still welded in place: {before} then {}",
        player.position.x
    );
}

#[test]
fn raycast_finds_the_block_and_the_cell_in_front_of_it() {
    let chunks = floor_world();
    // Looking straight down from above the floor.
    let hit = raycast_block(&chunks, (Vec3::new(8.5, 12.0, 8.5)).as_dvec3(), -Vec3::Y, 6.0);
    let (block, before) = hit.expect("ray should have hit the floor");
    assert_eq!(block, (8, 9, 8));
    assert_eq!(before, (8, 10, 8), "placement cell must be above the hit");
}

/// "Дать возможность ломать листву (пады), а не какой-то призрачный блок
/// на верхушке": a ray at any pad of a prickly pear's crown, in the air
/// cells round the clump that draws it, is a ray at that clump; and a ray
/// through the clump's cell where its crown draws nothing goes on.
#[test]
fn a_ray_at_a_pad_of_a_crown_cuts_the_crown_and_a_ray_through_its_air_does_not() {
    use primitive_shared::opuntia::{at_stage, crown_boxes, tree_cells, Stage};
    let mut chunks = floor_world();
    let mut chunk = chunks.get(primitive_shared::types::ChunkPos::new(0, 0)).unwrap().clone();
    let cells = tree_cells(3, 0, |_, _| 0).unwrap();
    for &((dx, dy, dz), id) in &cells {
        chunk.set((8 + dx) as usize, (9 + dy) as usize, (8 + dz) as usize, id);
    }
    chunks.insert(chunk);
    let (top, clump) = cells.iter().find(|(_, id)| *id == at_stage(Stage::Grown)).map(|&((_, dy, _), id)| (9 + dy, id)).unwrap();
    let cell = (8, top, 8);
    let size = primitive_shared::opuntia::crown_size(chunks.block_at(8, top - 1, 8).unwrap()).expect("a crown");
    let mut outside = 0;
    for (min, max) in crown_boxes(clump, cell, size) {
        let middle = Vec3::new(8.0 + (min[0] + max[0]) * 0.5, top as f32 + (min[1] + max[1]) * 0.5, 8.0 + (min[2] + max[2]) * 0.5);
        if (middle.x.floor(), middle.z.floor()) == (8.0, 8.0) {
            continue;
        }
        outside += 1;
        // From a block and a half further out, level with the pad and
        // looking back at it toward the trunk.
        let out = Vec3::new(middle.x - 8.5, 0.0, middle.z - 8.5).normalize_or(Vec3::X);
        let eye = middle + out * 1.5;
        if (eye - Vec3::new(8.5, top as f32 + 0.5, 8.5)).length() > CROWN_CUT_REACH {
            continue;
        }
        let hit = raycast_block(&chunks, eye.as_dvec3(), -out, 4.0).map(|(hit, _)| hit);
        assert_eq!(hit, Some(cell), "a ray at the pad at {middle:?} from {eye:?}");
    }
    assert!(outside > 6, "a grown tree's crown drew only {outside} pieces out of its cell");
    // The walk passes the clump's own cell by -- the shrub's box that was
    // there stood in the air of the crown -- and leaves it to the pads.
    let walked = ray_enters_block(&chunks, [8.5, top as f32 + 0.99, 8.5], [0.0, -1.0, 0.0], [8, top, 8], 0.0, 1.0, false);
    assert!(walked.is_none(), "the walk stopped on a crowned clump's own cell");
}

/// **A layer laid under a standing player lifts the feet at once and the
/// view the way a step does** -- "ставлю под себя слои земли, игрока резко
/// ставит на новый слой". Layer on layer, a quarter at a time: each one
/// arrives in the cell the feet are in, the collider is stood on its top
/// in the frame it arrives, and the eye follows over the step's easing
/// rather than in that frame.
#[test]
fn a_layer_laid_under_a_standing_player_lifts_the_view_as_gently_as_a_step() {
    let mut chunks = floor_world();
    let dt = 1.0 / 60.0;
    let mut player = Player::new(Vec3::new(8.5, 10.0, 8.5).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..30 {
        player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, dt);
    }
    let view = |p: &Player| p.eye_position().y as f32 - p.view_step_lag();
    let mut seen = vec![(player.position.y as f32, view(&player))];
    for quarters in 1..=3u8 {
        let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
        chunk.set(8, 10, 8, primitive_shared::dig::lowered(primitive_shared::types::BLOCK_DIRT, quarters));
        chunks.insert(chunk);
        for _ in 0..30 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, dt);
            seen.push((player.position.y as f32, view(&player)));
        }
    }
    let feet = seen.last().unwrap().0;
    assert!((feet - 10.75).abs() < 0.02, "the feet are not on the third quarter: {feet}");
    let worst = |pick: fn(&(f32, f32)) -> f32| seen.windows(2).map(|w| (pick(&w[1]) - pick(&w[0])).abs()).fold(0.0f32, f32::max);
    assert!(worst(|h| h.0) > 0.2, "the collider no longer takes a layer at once ({:.3})", worst(|h| h.0));
    // A quarter eased over `STEP_SMOOTHING_SECONDS`: a few hundredths a
    // frame at the sharpest, where the snap was the whole quarter.
    assert!(worst(|h| h.1) < 0.08, "the view was put on the layer in one frame: {:.3} a frame", worst(|h| h.1));
}

// ------------------------------------------------------- a box in a wall

/// An upright box from `min` to `max`, turned `turn` radians about the
/// upright through `about`, as `box_in_solid` takes its corners: bit 0
/// across, bit 1 up, bit 2 along.
fn turned_box(min: Vec3, max: Vec3, about: Vec3, turn: f32) -> [Vec3; 8] {
    let spin = glam::Quat::from_rotation_y(turn);
    std::array::from_fn(|i| {
        let pick = |bit: usize, a: usize| if i & (1 << bit) == 0 { min[a] } else { max[a] };
        about + spin * (Vec3::new(pick(0, 0), pick(1, 1), pick(2, 2)) - about)
    })
}

/// "Игрок может задом войти в блок": a box of the body drawn under the eye
/// that reaches past a wall's face is in the wall, and one level with the
/// face, or a hair off it, is beside it.
#[test]
fn a_box_of_the_body_past_a_wall_s_face_is_in_it_and_one_on_the_face_is_not() {
    // A stone at (4, 10, 8): its east face at x = 5.
    let chunks = floor_with(4, 8, BLOCK_STONE);
    let feet = DVec3::new(5.3, 10.0, 8.5);
    let back = |reach: f32| turned_box(Vec3::new(-0.3 - reach, 0.4, -0.2), Vec3::new(-0.05, 1.2, 0.2), Vec3::ZERO, 0.0);
    assert!(box_in_solid(&chunks, feet, feet.y, &back(0.05)), "a back five hundredths into the wall is not in it");
    assert!(!box_in_solid(&chunks, feet, feet.y, &back(0.0)), "a back on the wall's face is in it");
    assert!(!box_in_solid(&chunks, feet, feet.y, &back(-0.01)), "a back a hundredth off the face is in it");
}

/// The ground the feet stand on is not a wall: a sole a hair into the turf,
/// mid-stride, is the stride's -- and so is the top of a step the body has
/// just gone up, drawn a step's trail below the collider.
#[test]
fn the_ground_under_the_soles_is_not_a_wall_for_the_body() {
    let chunks = floor_world();
    let feet = DVec3::new(8.5, 10.0, 8.5);
    let sole = turned_box(Vec3::new(-0.1, -0.015, -0.1), Vec3::new(0.1, 0.2, 0.1), Vec3::ZERO, 0.3);
    assert!(!box_in_solid(&chunks, feet, feet.y, &sole), "a sole a hair into the floor is in it");
    // Drawn a quarter below the collider after a step up: the floor the
    // collider stands on is still the ground...
    let trailing = DVec3::new(8.5, 9.75, 8.5);
    let shin = turned_box(Vec3::new(-0.1, 0.0, -0.1), Vec3::new(0.1, 0.5, 0.1), Vec3::ZERO, 0.0);
    assert!(!box_in_solid(&chunks, trailing, feet.y, &shin), "the floor the collider stands on is a wall for a trailing body");
    // ...and a body a quarter into a floor it does not stand on is in it.
    assert!(box_in_solid(&chunks, trailing, trailing.y, &shin), "a shin a quarter into a floor is not in it");
}

/// **The corner of a wall pushed into the middle of a turned shirt's back**
/// has no corner of the shirt inside it, and is in it all the same: the
/// test is the boxes against each other, not the corners.
#[test]
fn the_corner_of_a_wall_in_the_middle_of_a_turned_box_is_found() {
    // A stone at (4, 10, 8): its corner edge, upright, at x = 5, z = 9.
    let chunks = floor_with(4, 8, BLOCK_STONE);
    let feet = DVec3::new(5.0, 10.0, 9.0);
    // A box a quarter deep and six tenths across, from the feet, its back
    // square to the diagonal out of the corner, and the corner `into` past
    // that back.
    let shirt = |into: f32| {
        let out = Vec3::new(1.0, 0.0, 1.0).normalize();
        let middle = out * (0.125 - into);
        turned_box(middle + Vec3::new(-0.3, 0.5, -0.125), middle + Vec3::new(0.3, 1.2, 0.125), middle, std::f32::consts::FRAC_PI_4)
    };
    let stone = |c: &Vec3| (-1.0..0.0).contains(&c.x) && (-1.0..0.0).contains(&c.z);
    assert_eq!(shirt(0.05).iter().filter(|c| stone(c)).count(), 0, "the fixture is wrong: a corner of the shirt is in the stone");
    assert!(box_in_solid(&chunks, feet, feet.y, &shirt(0.05)), "a wall's corner five hundredths into a shirt's back is not in it");
    assert!(!box_in_solid(&chunks, feet, feet.y, &shirt(-0.02)), "a shirt two hundredths off a wall's corner is in it");
}
