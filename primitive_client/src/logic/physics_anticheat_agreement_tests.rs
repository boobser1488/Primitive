use super::*;
use primitive_server::logic::anticheat::{AntiCheat, Verdict};
use primitive_server::logic::world::World;
use primitive_server::settings::AntiCheatSettings;
use primitive_shared::types::ChunkPos;

/// The world, from the same generator, in both crates' terms.
fn matching_worlds(seed: u32) -> (ChunkManager, World) {
    let generator = primitive_shared::worldgen::WorldGen::new(seed);
    let mut chunks = ChunkManager::new(4);
    for cx in -1..=1 {
        for cz in -1..=1 {
            chunks.insert(generator.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    // The anti-cheat reads the *cached* world, so the chunks it
    // will ask about have to be in it -- inserted from the same
    // generator, so both sides are looking at the same ground.
    let server_world = World::new(seed, 64);
    for cx in -1..=1 {
        for cz in -1..=1 {
            server_world.insert(generator.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    (chunks, server_world)
}

/// **The client's clock, read off the wall the way the server's is.**
///
/// These tests used to step a fixed three physics frames per message
/// and sleep 50 ms between messages, which on a quiet machine is the
/// same thing. Under `cargo test` with every core busy it is not: the
/// sleep overshoots, by hundreds of milliseconds at a time, and the
/// anti-cheat -- which times everything with `Instant::now()` -- saw a
/// body stay in the air several times longer than the simulation had
/// kept it there. A swimmer treading water at the surface for one
/// simulated second was *hovering* for three real ones; the test went
/// red with `W_HOVER`, blaming the physics for the scheduler, and green
/// on the rerun.
///
/// A real client has no such gap: its frame time is measured with the
/// same clock the server reads. So the frames here are counted off it
/// too. **A stall past a second is forgiven rather than repaid**: the
/// anti-cheat's own `dt` is clamped to a second, and stepping the rest
/// on the next message would move the player further in one update
/// than its speed budget allows, which is a violation this helper
/// invented rather than one the physics made.
struct WallClock {
    last: std::time::Instant,
    /// Frames the wall clock has handed out and physics has not
    /// stepped yet, fractions included.
    owed: f32,
    stepped: usize,
}

impl WallClock {
    /// Started beside the anti-cheat, which is when its clock starts.
    fn start() -> Self {
        Self {
            last: std::time::Instant::now(),
            owed: 0.0,
            stepped: 0,
        }
    }

    /// Waits one send interval and hands back the physics frames that
    /// really passed, numbered on from where the last call stopped.
    /// Never empty, so a loop driven by it always moves.
    fn next_send(&mut self, frames_per_update: usize) -> std::ops::Range<usize> {
        std::thread::sleep(std::time::Duration::from_secs_f32(
            frames_per_update as f32 / 60.0,
        ));
        let now = std::time::Instant::now();
        self.owed += now.duration_since(self.last).as_secs_f32() * 60.0;
        self.last = now;
        let frames = (self.owed as usize).clamp(1, 60);
        self.owed = (self.owed - frames as f32).clamp(0.0, 1.0);
        let from = self.stepped;
        self.stepped += frames;
        from..self.stepped
    }

    fn stepped(&self) -> usize {
        self.stepped
    }
}

/// Walks a player around and hands every position to the anti-cheat
/// the way the client would.
fn walk_and_judge(seed: u32, wall_hugging: bool, seconds: f32) -> Vec<String> {
    let (chunks, world) = matching_worlds(seed);
    let start = {
        let generator = primitive_shared::worldgen::WorldGen::new(seed);
        Vec3::new(8.5, generator.height_at(8, 8) as f32 + 2.0, 8.5)
    };
    let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
    // Every limit at its shipped value. The speed budget and the
    // rate limits are token buckets that refill against the wall
    // clock, so this test runs in **real time** -- a simulation
    // that ran a minute of walking in a millisecond would empty
    // every bucket and report violations that say nothing about how
    // the player moved.
    let mut anticheat = AntiCheat::new(
        AntiCheatSettings::default(),
        8,
        (f64::from(start.x), f64::from(start.y), f64::from(start.z)),
    );

    let mut complaints = Vec::new();
    let mut rng = super::solidity_tests::Wander(seed ^ 0xBEEF);
    let mut dir = Vec3::X;
    let mut sequence = 0u32;
    // The client sends its position at `player_update_hz`, not every
    // frame, so the anti-cheat sees one message per several frames --
    // and that is what its speed budget is calibrated against.
    let frames_per_update = 3;
    let frames = (seconds * 60.0) as usize;

    // The client sends at `player_update_hz` and the frame loop runs
    // at the frame rate; both are real time, and so is the budget
    // being tested -- see `WallClock`.
    let mut clock = WallClock::start();
    while clock.stepped() < frames {
        for frame in clock.next_send(frames_per_update) {
            if frame % 7 == 0 {
                let angle = rng.next() * std::f32::consts::TAU;
                dir = Vec3::new(angle.cos(), 0.0, angle.sin());
            }
            if wall_hugging {
                // Straight at whatever is nearest, over and over: the
                // case the complaint is about.
                dir = Vec3::new(
                    (frame as f32 * 0.11).cos(),
                    0.0,
                    (frame as f32 * 0.11).sin(),
                );
            }
            let jump = rng.next() > 0.9;
            player.update(&chunks, &[], dir, Vec3::X, jump, jump, true, 1.0 / 60.0);
        }
        sequence += 1;
        let verdict = anticheat.check_transform(
            player.position.x,
            player.position.y,
            player.position.z,
            player.grounded,
            sequence,
            &world,
        );
        match verdict {
            Verdict::Allow => {}
            Verdict::Reject { reason, .. } => complaints.push(reason),
            Verdict::Kick(reason) => complaints.push(format!("kick: {reason}")),
        }
    }
    complaints
}

/// **The three numbers the client and the server both have an
/// opinion about, checked against each other.**
///
/// Everything else in this module walks a player around and asks the
/// real anti-cheat what it thought. That catches a disagreement in
/// the shape of the movement; it cannot catch a disagreement in the
/// *limits*, because a walk that never approaches one proves nothing
/// about where it is. And the limits are exactly the thing written
/// down twice: `move_speed` and `SPRINT_MULTIPLIER` live here,
/// `max_horizontal_speed` lives in the server's settings file, and
/// the only thing holding them together is a comment on
/// [`SPRINT_MULTIPLIER`] saying what the other one is.
///
/// Raise the sprint without raising the budget and every sprinting
/// player on a server is rubber-banded -- and what they report is
/// "it teleports me when I run", which names neither number. So the
/// client's fastest honest move is *measured*, by running the real
/// collider, and held against the server's own default.
#[test]
fn the_fastest_an_honest_client_can_move_fits_inside_the_servers_limits() {
    let limits = AntiCheatSettings::default();
    let chunks = super::tests::floor_world();

    // Flat out, on the flattest, grippiest thing there is.
    let mut runner = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..600 {
        runner.update(&chunks, &[], Vec3::X, Vec3::X, false, false, true, 1.0 / 60.0);
    }
    let sprint = runner.horizontal_speed();
    assert!(
        sprint < limits.max_horizontal_speed,
        "a sprint of {sprint} b/s is at or past the server's budget of {}",
        limits.max_horizontal_speed
    );

    // A jump is a climb with no ground under it, which is the shape
    // of the flight cheat: it has to fit inside the run the server
    // allows before it calls the client a liar.
    let mut jumper = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    jumper.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
    let floor = jumper.position.y;
    jumper.update(&chunks, &[], Vec3::ZERO, Vec3::X, true, true, false, 1.0 / 60.0);
    let mut apex = jumper.position.y;
    for _ in 0..600 {
        jumper.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, false, 1.0 / 60.0);
        apex = apex.max(jumper.position.y);
        if jumper.grounded {
            break;
        }
    }
    let climb = apex - floor;
    assert!(
        climb < f64::from(limits.max_airborne_ascent),
        "a jump climbs {climb} blocks against an allowance of {}",
        limits.max_airborne_ascent
    );

    // ...and the fastest a body ever falls, which is a constant here
    // and a limit there.
    assert!(
        TERMINAL_VELOCITY.abs() < limits.max_vertical_speed,
        "terminal velocity {} is past the server's vertical limit of {}",
        TERMINAL_VELOCITY.abs(),
        limits.max_vertical_speed
    );
}

#[test]
fn ordinary_movement_is_never_mistaken_for_cheating() {
    for seed in [1337u32, 2024] {
        let complaints = walk_and_judge(seed, false, 1.5);
        assert!(
            complaints.is_empty(),
            "seed {seed}: the server would have corrected an ordinary player: {complaints:?}"
        );
    }
}

#[test]
fn running_into_walls_is_never_mistaken_for_cheating() {
    // The reported symptom, in the form the server sees it: a player
    // pressed into terrain, over and over, from every angle.
    for seed in [1337u32, 2024] {
        let complaints = walk_and_judge(seed, true, 1.5);
        assert!(
            complaints.is_empty(),
            "seed {seed}: running into walls got the player corrected: {complaints:?}"
        );
    }
}

/// A stone floor to y = 10 with `block` standing on the far half of
/// it, in both crates' terms.
///
/// Half rather than all of it because the case worth testing is the
/// *transition*: a player who starts on top of the thing never asks
/// the collider to lift them onto it, and lifting is the half of
/// this the anti-cheat has an opinion about.
fn matching_ledge(block: primitive_shared::types::BlockId) -> (ChunkManager, World) {
    use primitive_shared::types::{Chunk, CHUNK_VOLUME};
    let mut blocks = vec![primitive_shared::types::BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..=10 {
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, y, z)] = primitive_shared::types::BLOCK_STONE;
            }
        }
    }
    for z in 0..16 {
        for x in 8..16 {
            blocks[Chunk::index(x, 11, z)] = block;
        }
    }
    let mut chunks = ChunkManager::new(4);
    let world = World::new(1, 64);
    for cx in -1..=1 {
        for cz in -1..=1 {
            let chunk = Chunk {
                pos: ChunkPos::new(cx, cz),
                blocks: blocks.clone(),
            };
            chunks.insert(chunk.clone());
            world.insert(chunk);
        }
    }
    (chunks, world)
}

/// Walks east off the bare floor and onto the ledge, reporting
/// whatever the server made of it.
fn walk_onto_ledge(block: primitive_shared::types::BlockId) -> Vec<String> {
    let (chunks, world) = matching_ledge(block);
    let start = Vec3::new(2.5, 11.0, 8.5);
    let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut anticheat = AntiCheat::new(
        AntiCheatSettings::default(),
        8,
        (f64::from(start.x), f64::from(start.y), f64::from(start.z)),
    );

    let mut complaints = Vec::new();
    let mut sequence = 0u32;
    let frames_per_update = 3;
    // Two seconds at a walk: five and a half blocks to the ledge
    // against the eight and a half a walk covers, which leaves room
    // for the acceleration at the start without leaving so much
    // that a stuck player looks like a slow one.
    // Real time, for the same reason `walk_and_judge` runs in it: the
    // speed budget is a token bucket refilling against the wall clock.
    let mut clock = WallClock::start();
    while clock.stepped() < 120 {
        for _ in clock.next_send(frames_per_update) {
            // Straight at the ledge and over it, never jumping: a jump
            // would clear the lip on its own and prove nothing about
            // the step.
            player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, true, 1.0 / 60.0);
        }
        sequence += 1;
        match anticheat.check_transform(
            player.position.x,
            player.position.y,
            player.position.z,
            player.grounded,
            sequence,
            &world,
        ) {
            Verdict::Allow => {}
            Verdict::Reject { reason, .. } => complaints.push(reason),
            Verdict::Kick(reason) => complaints.push(format!("kick: {reason}")),
        }
    }
    assert!(
        player.position.x > 8.0,
        "the player never reached the ledge (x = {}), so nothing was tested",
        player.position.x
    );
    complaints
}

#[test]
fn stepping_onto_a_part_height_block_is_never_mistaken_for_flying() {
    // **The two blocks in the world that are not a whole cell**, and
    // the exact case the anti-cheat's four-corner ground probe was
    // written for. Stepping up, the client raises the player before
    // gravity has anything to say about it: for a frame they are
    // above the floor they left, moving upward, and claiming to be
    // grounded -- which is what a flight cheat looks like from the
    // server's side.
    //
    // Nothing tested it. The probe was fixed on the strength of an
    // argument, and an argument is what this replaces.
    // **Only what a step can actually climb.** The list is derived
    // from the block table, and the table has furniture in it now:
    // a table is six eighths tall, which is above
    // `PLAYER_STEP_HEIGHT` and therefore something a player walks
    // *into* rather than onto -- correctly, and the same as a wall.
    // Walking at one and asserting nothing went wrong tested the
    // wall, not the step, and the guard inside `walk_onto_ledge`
    // said so out loud.
    for (block, name, height) in super::tests::part_height_blocks() {
        if height > primitive_shared::geometry::PLAYER_STEP_HEIGHT {
            continue;
        }
        let complaints = walk_onto_ledge(block);
        assert!(
            complaints.is_empty(),
            "walking onto a {name} got the player corrected: {complaints:?}"
        );
    }
}

#[test]
fn jumping_out_of_the_water_is_never_mistaken_for_flying() {
    // The clamber onto a bank and the jump off a ford's bottom are both
    // a rise that goes on after the water ends, with no ground claimed
    // -- the flight check's own signature -- and the server's copy of
    // "is there water here" has to carry them to where a jump would.
    // A ford a cell deep with a bank a block over its floor, and water
    // two and ten deep with one a block over the water, waded and swum at
    // with jump held.
    use primitive_shared::types::{Chunk, BLOCK_STONE, BLOCK_WATER, CHUNK_VOLUME};
    for (depth, bank, start) in [(1usize, 11usize, Vec3::new(8.5, 10.0, 8.5)), (2, 13, Vec3::new(8.5, 10.0, 8.5)), (10, 21, Vec3::new(8.0, 15.0, 8.5))] {
        let mut blocks = vec![primitive_shared::types::BLOCK_AIR; CHUNK_VOLUME];
        for y in 0..bank {
            for z in 0..16 {
                for x in 0..16 {
                    let shore = x >= 10 && y < bank;
                    let id = if y < 10 || shore {
                        BLOCK_STONE
                    } else if y < 10 + depth {
                        BLOCK_WATER
                    } else {
                        continue;
                    };
                    blocks[Chunk::index(x, y, z)] = id;
                }
            }
        }
        let mut chunks = ChunkManager::new(4);
        let world = World::new(1, 64);
        for cx in -1..=1 {
            for cz in -1..=1 {
                let chunk = Chunk { pos: ChunkPos::new(cx, cz), blocks: blocks.clone() };
                chunks.insert(chunk.clone());
                world.insert(chunk);
            }
        }
        let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
        let mut anticheat =
            AntiCheat::new(AntiCheatSettings::default(), 8, (f64::from(start.x), f64::from(start.y), f64::from(start.z)));
        let mut complaints = Vec::new();
        let mut sequence = 0u32;
        let mut frame = 0usize;
        let mut stood = false;
        let mut clock = WallClock::start();
        while clock.stepped() < 360 {
            for _ in clock.next_send(3) {
                player.update(&chunks, &[], Vec3::X, Vec3::X, frame.is_multiple_of(30) || depth > 1, true, false, 1.0 / 60.0);
                frame += 1;
                stood |= player.grounded && (player.position.y - bank as f64).abs() < 0.01;
            }
            sequence += 1;
            match anticheat.check_transform(player.position.x, player.position.y, player.position.z, player.grounded, sequence, &world) {
                Verdict::Allow => {}
                Verdict::Reject { reason, .. } => complaints.push(format!("at {:?}: {reason}", player.position)),
                Verdict::Kick(reason) => complaints.push(format!("kick at {:?}: {reason}", player.position)),
            }
        }
        assert!(stood, "{depth} deep: never got out onto the bank, ended at {:?}", player.position);
        assert!(complaints.is_empty(), "{depth} deep: getting out of the water was corrected: {complaints:?}");
    }
}

/// A stone floor to y = 9 with water over it to y = 19, in both
/// crates' terms.
fn matching_lake() -> (ChunkManager, World) {
    use primitive_shared::types::{Chunk, BLOCK_STONE, BLOCK_WATER, CHUNK_VOLUME};
    let mut blocks = vec![primitive_shared::types::BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..primitive_shared::types::CHUNK_SIZE_Y {
        let id = if y < 10 {
            BLOCK_STONE
        } else if y < 20 {
            BLOCK_WATER
        } else {
            primitive_shared::types::BLOCK_AIR
        };
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, y, z)] = id;
            }
        }
    }
    let mut chunks = ChunkManager::new(4);
    let world = World::new(1, 64);
    for cx in -1..=1 {
        for cz in -1..=1 {
            let chunk = Chunk {
                pos: ChunkPos::new(cx, cz),
                blocks: blocks.clone(),
            };
            chunks.insert(chunk.clone());
            world.insert(chunk);
        }
    }
    (chunks, world)
}

#[test]
fn swimming_up_a_lake_is_never_mistaken_for_flying() {
    // **Rising is what a cheat does and what a swimmer does**, and
    // the only thing telling them apart is that both sides agree
    // there is water here. The client decides that from the deepest
    // water anywhere inside the collider; the server decides it from
    // three sample heights up the same column. Two rules for one
    // question, and nothing held them together -- every test in this
    // module walked.
    //
    // A disagreement here does not look like a bug. It looks like
    // lag: the swimmer is snapped back down, once, somewhere near
    // the surface, and only sometimes.
    let (chunks, world) = matching_lake();
    // Feet on the bed, head well under: the whole climb, surfacing
    // included, is what has to survive.
    let start = Vec3::new(8.5, 10.0, 8.5);
    let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut anticheat = AntiCheat::new(
        AntiCheatSettings::default(),
        8,
        (f64::from(start.x), f64::from(start.y), f64::from(start.z)),
    );

    let mut complaints = Vec::new();
    let mut sequence = 0u32;
    let frames_per_update = 3;
    let mut highest = start.y;
    let mut clock = WallClock::start();
    while clock.stepped() < 300 {
        for _ in clock.next_send(frames_per_update) {
            // Holding jump, which is how you swim upward, and pressing
            // forward so the hover check's horizontal requirement is
            // met -- a swimmer treading water in one spot is a case the
            // server deliberately leaves alone.
            player.update(&chunks, &[], Vec3::X, Vec3::X, true, true, true, 1.0 / 60.0);
            highest = highest.max(player.position.y as f32);
        }
        sequence += 1;
        match anticheat.check_transform(
            player.position.x,
            player.position.y,
            player.position.z,
            player.grounded,
            sequence,
            &world,
        ) {
            Verdict::Allow => {}
            Verdict::Reject { reason, .. } => {
                complaints.push(format!("at y={:.2}: {reason}", player.position.y))
            }
            Verdict::Kick(reason) => {
                complaints.push(format!("kick at y={:.2}: {reason}", player.position.y))
            }
        }
    }
    assert!(
        highest > 17.0,
        "the swimmer never climbed (highest y = {highest}), so nothing was tested"
    );
    assert!(
        complaints.is_empty(),
        "swimming up got the player corrected: {complaints:?}"
    );
}

#[test]
fn climbing_out_of_a_lake_onto_a_shore_is_never_mistaken_for_flying() {
    // **A new way to rise is a new thing for the anti-cheat to
    // dislike.** The ledge climb used to stop where `swimming` did,
    // which is under the surface; it now carries the player up to
    // the waterline and a little past it on the coast (see
    // `Player::afloat`). Those last few frames are the dangerous
    // ones: the client is rising, is not on the ground, and the
    // server's own water samples are about to stop finding water.
    //
    // A correction here would look like the lake spitting the player
    // back in, once, at the last moment, and only sometimes -- which
    // is the shape of complaint that takes a week to place.
    let (chunks, world) = matching_lake();
    let (chunks, world) = {
        use primitive_shared::types::{ChunkPos, BLOCK_STONE};
        // The same shore both tests use: solid to the waterline at
        // x >= 10, in both crates' terms.
        let mut chunks = chunks;
        let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
        for x in 10..16 {
            for z in 0..16 {
                for y in 0..20 {
                    chunk.set(x, y, z, BLOCK_STONE);
                }
            }
        }
        chunks.insert(chunk.clone());
        world.insert(chunk.unpack());
        (chunks, world)
    };

    let start = Vec3::new(8.5, 15.0, 8.5);
    let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut anticheat = AntiCheat::new(
        AntiCheatSettings::default(),
        8,
        (f64::from(start.x), f64::from(start.y), f64::from(start.z)),
    );

    let mut complaints = Vec::new();
    let mut sequence = 0u32;
    let frames_per_update = 3;
    let mut escaped = false;
    let mut clock = WallClock::start();
    while clock.stepped() < 300 {
        for _ in clock.next_send(frames_per_update) {
            player.update(&chunks, &[], Vec3::X, Vec3::X, true, true, false, 1.0 / 60.0);
            escaped |= player.grounded && !player.in_water;
        }
        sequence += 1;
        match anticheat.check_transform(
            player.position.x,
            player.position.y,
            player.position.z,
            player.grounded,
            sequence,
            &world,
        ) {
            Verdict::Allow => {}
            Verdict::Reject { reason, .. } => {
                complaints.push(format!("at y={:.2}: {reason}", player.position.y))
            }
            Verdict::Kick(reason) => {
                complaints.push(format!("kick at y={:.2}: {reason}", player.position.y))
            }
        }
    }
    assert!(
        escaped,
        "the player never got out of the water, so nothing was tested"
    );
    assert!(
        complaints.is_empty(),
        "climbing out of the lake got the player corrected: {complaints:?}"
    );
}

#[test]
fn floating_at_the_surface_is_never_mistaken_for_hovering() {
    // The other half, and the one the hover check can reach: a
    // swimmer who has arrived at the surface stops climbing, keeps
    // moving horizontally, and has nothing but water underneath --
    // airborne, level, and over air, which is three of the four
    // things `W_HOVER` is looking for. The fourth is that the server
    // still sees water at one of its sample heights, and a swimmer
    // floats with most of the body *out* of it.
    let (chunks, world) = matching_lake();
    let start = Vec3::new(8.5, 18.0, 8.5);
    let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut anticheat = AntiCheat::new(
        AntiCheatSettings::default(),
        8,
        (f64::from(start.x), f64::from(start.y), f64::from(start.z)),
    );

    // Long enough to pass `max_hover_seconds` several times over,
    // because a hover flag needs the clock as well as the geometry.
    let seconds = AntiCheatSettings::default().max_hover_seconds * 3.0 + 1.0;
    let updates = (seconds * 20.0) as usize;
    let mut complaints = Vec::new();
    let mut sequence = 0u32;
    let mut clock = WallClock::start();
    while clock.stepped() < updates * 3 {
        for _ in clock.next_send(3) {
            player.update(&chunks, &[], Vec3::X, Vec3::X, false, false, true, 1.0 / 60.0);
        }
        sequence += 1;
        match anticheat.check_transform(
            player.position.x,
            player.position.y,
            player.position.z,
            player.grounded,
            sequence,
            &world,
        ) {
            Verdict::Allow => {}
            Verdict::Reject { reason, .. } => {
                complaints.push(format!("at y={:.2}: {reason}", player.position.y))
            }
            Verdict::Kick(reason) => {
                complaints.push(format!("kick at y={:.2}: {reason}", player.position.y))
            }
        }
    }
    assert!(
        complaints.is_empty(),
        "floating at the surface got the player corrected: {complaints:?}"
    );
}


#[test]
fn a_part_height_block_is_stood_on_at_its_own_height() {
    // What the step is *for*, and the number both sides have to
    // agree about: the collider rests on the top of the box, not on
    // the top of the cell. If these ever came apart the player would
    // stand a quarter of a block inside a campfire or a half block
    // above it, and the server would see a position its own ground
    // probe could not explain.
    for (block, name, height) in super::tests::part_height_blocks() {
        let (chunks, _) = matching_ledge(block);
        let mut player = Player::new((Vec3::new(12.5, 13.0, 8.5)).as_dvec3(), DEFAULT_MOVE_SPEED);
        for _ in 0..90 {
            player.update(&chunks, &[], Vec3::ZERO, Vec3::X, false, false, true, 1.0 / 60.0);
        }
        assert!(
            (player.position.y - f64::from(11.0 + height)).abs() < 0.05,
            "a player dropped onto a {name} settled at {} rather than {}",
            player.position.y,
            11.0 + height
        );
        assert!(player.grounded, "...and did not think they had landed");
    }
}

/// **The sprint is forwards on both sides of the wire, and at one angle.**
/// The client turns a sprint held while backing off into a walk
/// (`SPRINT_ARC_COS`); the server bills a move that far off the facing
/// against `BACKING_SPEED`. Two cosines written twice are the limits this
/// module exists to hold together, and an honest client backing away with
/// the sprint key held -- measured by running the real collider -- has to
/// be under the server's pace for it, or every player who backs off from a
/// boar is rubber-banded.
#[test]
fn backing_off_with_the_sprint_held_fits_inside_the_servers_pace_for_backing_off() {
    use primitive_server::logic::anticheat::{BACKING_ARC_COS, BACKING_SPEED};
    assert_eq!(SPRINT_ARC_COS, BACKING_ARC_COS, "the client and the server disagree on what is ahead");
    let chunks = super::tests::floor_world();
    // The sprint key held, gated the way the frame gates it (`frame::body`).
    let (wish, ahead) = (Vec3::NEG_X, Vec3::X);
    let sprinting = sprints_toward(wish, ahead);
    let mut backer = Player::new((Vec3::new(8.0, 10.0, 8.0)).as_dvec3(), DEFAULT_MOVE_SPEED);
    for _ in 0..600 {
        backer.update(&chunks, &[], wish, ahead, false, false, sprinting, 1.0 / 60.0);
    }
    let pace = backer.horizontal_speed();
    assert!(pace < BACKING_SPEED, "backing off with the sprint held is {pace} b/s, past the server's {BACKING_SPEED}");
}

/// **One sweep, two worlds, the same boxes.** The client walks its chunk
/// store and the server its cached world, both through the engine's walk
/// (`bad_engine_voxel::collide::for_each_box`) and the game's one answer for
/// what a block is to a body (`collider::BodyBoxes`). Asked of the same
/// ground strewn with every partial block, the two must hand over the same
/// boxes in the same order, bit for bit -- a store that answered a column
/// differently (a wrap, an edge of the world, an unarrived chunk taken for
/// air) is a wall one side walks into and the other does not.
#[test]
fn the_server_and_the_client_hand_the_sweep_the_same_boxes() {
    use primitive_shared::collider::{for_each_box, sweep_axis, BodyBoxes};
    let chunks = super::sweep_identity_tests::strewn_world();
    let world = World::new(1337, 64);
    for cx in -1..=1 {
        for cz in -1..=1 {
            world.insert(chunks.get(ChunkPos::new(cx, cz)).expect("the strewn world is nine chunks").unpack());
        }
    }
    let generator = primitive_shared::worldgen::WorldGen::new(1337);
    let mut compared = 0usize;
    for gz in -20..36 {
        for gx in -20..36 {
            let y = generator.height_at(gx, gz) as f32 + 0.5;
            let min = [gx as f32 + 0.2, y, gz as f32 + 0.4];
            let max = [gx as f32 + 0.8, y + 1.8, gz as f32 + 1.0];
            let (mut client, mut server) = (Vec::new(), Vec::new());
            for_each_box(&chunks, &BodyBoxes, min, max, |lo, hi, bark| client.push((lo, hi, bark)));
            for_each_box(&world, &BodyBoxes, min, max, |lo, hi, bark| server.push((lo, hi, bark)));
            assert_eq!(client, server, "the two sides see different boxes round ({gx}, {y}, {gz})");
            for axis in 0..3 {
                let a = sweep_axis(&chunks, &BodyBoxes, min, max, -0.6, axis, []);
                let b = sweep_axis(&world, &BodyBoxes, min, max, -0.6, axis, []);
                assert_eq!(a, b, "the two sides sweep differently at ({gx}, {y}, {gz}) along {axis}");
            }
            compared += client.len();
        }
    }
    assert!(compared > 2_000, "only {compared} boxes compared: the strewn world is mostly air");
}

/// `matching_lake`, with a wall of stone across it at x 20..=22 from the bed
/// to over the surface, and one hole through the wall's bottom row: the cell
/// at y = 10, z = 8, a block high.
fn matching_lake_with_a_tunnel() -> (ChunkManager, World) {
    use primitive_shared::types::{Chunk, BLOCK_AIR, BLOCK_STONE, BLOCK_WATER, CHUNK_SIZE_Y, CHUNK_VOLUME};
    let mut chunks = ChunkManager::new(4);
    let world = World::new(1, 64);
    for cx in -1..=1 {
        for cz in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for y in 0..CHUNK_SIZE_Y {
                for z in 0..16 {
                    for x in 0..16 {
                        let (wx, wz) = (cx * 16 + x as i32, cz * 16 + z as i32);
                        let wall = (20..=22).contains(&wx) && (10..24).contains(&y) && !(y == 10 && wz == 8);
                        blocks[Chunk::index(x, y, z)] = if y < 10 || wall {
                            BLOCK_STONE
                        } else if y < 20 {
                            BLOCK_WATER
                        } else {
                            BLOCK_AIR
                        };
                    }
                }
            }
            let chunk = Chunk { pos: ChunkPos::new(cx, cz), blocks };
            chunks.insert(chunk.clone());
            world.insert(chunk);
        }
    }
    (chunks, world)
}

/// **A swimmer lying along the water through a tunnel a block high is never
/// taken for a cheat.** The body that goes through has its feet in the floor
/// under the hole -- a swimmer lies down into the top of their own body
/// (`LYING_ALONG`), and the feet are where the server reads every position
/// it is sent -- so this is the case where the two sides look at the most
/// different places: the anticheat's water samples at the feet and the waist
/// are in the rock, and only the one at the head is in the water.
#[test]
fn diving_through_a_tunnel_a_block_high_is_never_mistaken_for_cheating() {
    let (chunks, world) = matching_lake_with_a_tunnel();
    let start = Vec3::new(16.5, 18.2, 8.5);
    let mut player = Player::new(start.as_dvec3(), DEFAULT_MOVE_SPEED);
    let mut anticheat = AntiCheat::new(
        AntiCheatSettings::default(),
        8,
        (f64::from(start.x), f64::from(start.y), f64::from(start.z)),
    );
    let mut complaints = Vec::new();
    let mut sequence = 0u32;
    let mut lying_in_the_tunnel = true;
    let mut clock = WallClock::start();
    while clock.stepped() < 900 && player.position.x < 23.5 {
        for _ in clock.next_send(3) {
            // The eye on the tunnel's floor a little ahead, and a stroke
            // along it: a diver looks steeply down at the hole, or the water
            // holds them up short of it (see the physics test of the same
            // dive). The floor keeps the body in the hole once it is in.
            let eye = player.eye_position().as_vec3();
            let look = (Vec3::new(eye.x + 0.6, 10.25, 8.5) - eye).normalize();
            player.update(&chunks, &[], Vec3::X, look, false, false, false, 1.0 / 60.0);
            if (20.5..22.5).contains(&player.position.x) {
                lying_in_the_tunnel &= player.lying_along;
            }
        }
        sequence += 1;
        match anticheat.check_transform(
            player.position.x,
            player.position.y,
            player.position.z,
            player.grounded,
            sequence,
            &world,
        ) {
            Verdict::Allow => {}
            Verdict::Reject { reason, .. } => complaints.push(format!("at {:?}: {reason}", player.position)),
            Verdict::Kick(reason) => complaints.push(format!("kick at {:?}: {reason}", player.position)),
        }
    }
    assert!(player.position.x >= 23.5, "the swimmer never got through the tunnel: at {:?}", player.position);
    assert!(lying_in_the_tunnel, "the swimmer stood up in a tunnel a block high");
    assert!(complaints.is_empty(), "the dive through the tunnel got the swimmer corrected: {complaints:?}");
}
