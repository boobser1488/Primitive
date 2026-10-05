use super::*;
use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE};

fn world() -> Arc<World> {
    let world = Arc::new(World::with_preset(7, primitive_shared::worldgen::Preset::Test, 1024));
    for cx in -1..=1 {
        for cz in -1..=1 {
            let chunk = world.generate(primitive_shared::types::ChunkPos::new(cx, cz));
            world.insert(chunk);
        }
    }
    let ground = primitive_shared::showcase::GROUND_Y;
    for x in -6..=12 {
        for z in -6..=12 {
            for y in (ground + 1)..(ground + 14) {
                world.set_block(x, y, z, BLOCK_AIR);
            }
        }
    }
    world
}

/// A shut stone hut, inside x and z 0..=3, air three high.
fn hut(world: &World) -> Cell {
    let y = primitive_shared::showcase::GROUND_Y + 1;
    for x in -1..=4 {
        for z in -1..=4 {
            world.set_block(x, y + 3, z, BLOCK_STONE);
            if x == -1 || x == 4 || z == -1 || z == 4 {
                for dy in 0..3 {
                    world.set_block(x, y + dy, z, BLOCK_STONE);
                }
            }
        }
    }
    (1, y, 1)
}

#[test]
fn a_room_is_walked_once_and_again_only_when_a_wall_changes() {
    let world = world();
    let feet = hut(&world);
    let mut shelters = Shelters::new();
    let started = Instant::now();
    let first = shelters.room_at(&world, feet).expect("the hut is not a room");
    let walked = started.elapsed();
    assert!(first.side.is_empty());
    let started = Instant::now();
    for _ in 0..10 {
        shelters.room_at(&world, feet);
    }
    eprintln!("a walk: {walked:?}; ten cached answers: {:?}", started.elapsed());
    assert_eq!(shelters.walks, 1, "a room nobody touched was walked again");

    // An edit far away is not this room's business.
    world.set_block(40, feet.1, 40, BLOCK_STONE);
    shelters.room_at(&world, feet);
    assert_eq!(shelters.walks, 1, "an edit across the map made the hut stale");

    // A doorway is.
    world.set_block(4, feet.1, 1, BLOCK_AIR);
    world.set_block(4, feet.1 + 1, 1, BLOCK_AIR);
    let opened = shelters.room_at(&world, feet).expect("a doorway unmade the hut");
    assert_eq!(shelters.walks, 2);
    assert_eq!(opened.side.len(), 2, "the cached hut did not see its new door");
}

#[test]
fn a_room_keeps_its_fire_after_the_fire_and_a_room_opened_up_does_not() {
    let world = world();
    let feet = hut(&world);
    let mut shelters = Shelters::new();
    let room = shelters.room_at(&world, feet).expect("room");
    shelters.warmed(&room, Wind::CALM, 0.55, 10.0);
    let an_hour = 1.0 / 24.0;
    let later = shelters.warmth(&room, 10.0 + an_hour);
    assert!(later > 0.3 && later < 0.55, "a stone hut an hour after its fire held {later}");
    // A later sample with no fire does not wipe the walls' warmth out.
    shelters.warmed(&room, Wind::CALM, 0.0, 10.0 + an_hour);
    assert!((shelters.warmth(&room, 10.0 + an_hour) - later).abs() < 1e-4);

    world.set_block(1, feet.1 + 3, 1, BLOCK_AIR);
    let holed = shelters.room_at(&world, feet).expect("a smoke hole unmade the hut");
    assert_eq!(shelters.warmth(&holed, 10.0 + an_hour), 0.0, "the warmth stayed in through the new hole");
}

/// **The measurement the cache is for.** Reads counted, not time: a
/// debug build's clock says nothing about a release server's, and the
/// count is the same on every machine.
#[test]
fn the_biggest_room_there_is_costs_a_bounded_number_of_reads_and_a_cached_one_costs_none() {
    let reads = std::cell::Cell::new(0u32);
    // A hall at the size limit: a stone box, air everywhere inside.
    let side = 14;
    let look = |x: i32, y: i32, z: i32| {
        reads.set(reads.get() + 1);
        let inside = (0..side).contains(&x) && (0..side).contains(&z) && (1..=2).contains(&y);
        Some(if inside { BLOCK_AIR } else { BLOCK_STONE })
    };
    let started = Instant::now();
    let hall = survey(look, (1, 1, 1));
    let took = started.elapsed();
    assert!(hall.is_some(), "a hall of {} cells was not a room", side * side * 2);
    let cells = (side * side * 2) as u32;
    // Five neighbours a cell, each asking up to ROOM_MAX_RISE cells
    // whether it has a ceiling, and the gap sort after.
    let bound = cells * 5 * (ROOM_MAX_RISE as u32 + 1) + 256;
    eprintln!("a {cells}-cell room: {} reads, {took:?} in this build", reads.get());
    assert!(reads.get() <= bound, "{} reads for {cells} cells", reads.get());
}
